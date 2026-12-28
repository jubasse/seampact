//! One tool run: every selected tool case run by a [`ToolSubject`] and compared with its expected
//! files under the intended differences, one tally per tool.

use std::num::NonZeroUsize;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_json::JsonValue;

use crate::differences::{DIFFERENCES_FILE, read_differences};
use crate::expected::files_below;
use crate::job_threads::run_in_job_order;
use crate::matcher::DifferenceLedger;
use crate::tool_discovery::{ToolCaseKind, ToolCasePath, discover_tool_cases};
use crate::tool_job::{ToolJob, ToolWork};
use crate::tool_outputs::{
    CaseOutcome, NamedOutput, OutputFormat, api_output_file, blessed_outputs, compare_outputs,
    expected_output, json_output, output_file,
};
use crate::tool_settlement::ToolSettlement;
use crate::{
    BundleAnswer, EXPECTED_DIRECTORY, ExpectedFilesUse, FIXTURES_DIRECTORY, Fixture, FixtureGlob,
    OpenApiAnswer, OracleError, OutputKind, SubjectAnswer, Tool, ToolSubject, ToolTally,
    ToolVerdict, discover_fixtures, read_bundle_case, read_diff_case, read_merge_case,
};

/// What a tool run compares.
#[derive(Debug, Clone, Default)]
pub struct ToolSelection {
    /// The one tool run, every tool when absent.
    pub tool: Option<Tool>,
    /// The cases, every one when absent; the global `diff-table` case runs only without a glob.
    pub case_glob: Option<FixtureGlob>,
    /// Whether the outputs are compared with the expected files or blessed as them.
    pub expected_files: ExpectedFilesUse,
}

/// The options file of a fixture or converted OpenAPI case.
const OPENAPI_OPTIONS_FILE: &str = "openapi.options.json";

/// The extension of an expected OpenAPI document.
const YAML_EXTENSION: &str = "yaml";

/// The IR of a converted OpenAPI case.
const CONVERTED_IR_FILE: &str = "ir.json";

/// The expected file of the global diff table case, under `fixtures/expected/`.
const DIFF_TABLE_FILE: &str = "diff-table.json";

/// How the verdict and `differences.yaml` name the global diff table case, which has no path.
const DIFF_TABLE_CASE: &str = "diff-table";

/// Runs every selected tool case of the repository at `repository_root` with `subject`.
///
/// Every case of every selected tool is a job: the jobs of all tools share the `thread_cap`
/// threads, and their outcomes are settled afterwards in tool and case order, so the verdict is
/// the one a run case after case gives. A bless run compares nothing: its verdict holds the files
/// to write, and a case that gives none is a problem.
///
/// # Errors
///
/// When a case file or an expected file cannot be read or has another shape, a CLI case's run
/// root cannot be prepared, or a worker thread cannot start or panicked.
pub fn run_tools(
    repository_root: &Utf8Path,
    selection: &ToolSelection,
    subject: &dyn ToolSubject,
    thread_cap: NonZeroUsize,
) -> Result<ToolVerdict, OracleError> {
    let differences = read_differences(repository_root, &repository_root.join(DIFFERENCES_FILE))?;
    let cases = discover_tool_cases(repository_root)?;
    let tools: Vec<Tool> = Tool::ALL
        .into_iter()
        .filter(|tool| selection.tool.is_none_or(|selected| selected == *tool))
        .collect();
    let context = ToolRun {
        repository_root,
        case_glob: selection.case_glob.as_ref(),
        subject,
        expected_files: selection.expected_files,
    };

    let mut jobs = Vec::new();

    for &tool in &tools {
        jobs.extend(context.plan_tool(tool, &cases)?);
    }

    let outcomes = run_in_job_order(
        &jobs,
        thread_cap,
        |job| start_rank(job.tool),
        |job| job.run(&context),
    )?;

    let ledger = DifferenceLedger::new(differences.differences);
    let mut settlement = ToolSettlement::new(ledger, selection.expected_files);
    let mut tallies = Vec::with_capacity(tools.len());
    let mut outcomes = jobs.iter().zip(outcomes).peekable();

    for tool in tools {
        let mut tally = ToolTally::new(tool);

        while let Some((job, outcome)) = outcomes.next_if(|(job, _)| job.tool == tool) {
            settlement.settle(&mut tally, &job.case, outcome?);
        }

        tallies.push(tally);
    }

    Ok(settlement.into_verdict(tallies))
}

/// The tools that take longest, in the order their cases should start: with fewer threads than
/// cases, the others fill the threads left.
const SLOWEST_FIRST: [Tool; 3] = [Tool::CliConfig, Tool::Cli, Tool::Lint];

/// Where the jobs of `tool` start: the slowest tools first, the others after them in
/// [`Tool::ALL`] order.
fn start_rank(tool: Tool) -> usize {
    SLOWEST_FIRST
        .iter()
        .position(|slow| *slow == tool)
        .unwrap_or(SLOWEST_FIRST.len())
}

/// The apis of one fixture that lint and openapi run for.
struct PlannedApis {
    /// Each api, with the IR this run compiled when blessing; without one the expected IR is read.
    apis: Vec<(String, Option<String>)>,
    /// The apis with expected files that no longer compile to an IR, none but when blessing.
    gone: Vec<String>,
}

/// What the cases of one tool run share: the repository, the case selection and the subject.
pub(crate) struct ToolRun<'run> {
    pub(crate) repository_root: &'run Utf8Path,
    pub(crate) case_glob: Option<&'run FixtureGlob>,
    pub(crate) subject: &'run dyn ToolSubject,
    pub(crate) expected_files: ExpectedFilesUse,
}

impl ToolRun<'_> {
    /// The jobs of `tool`, one per selected case, in case order.
    fn plan_tool(&self, tool: Tool, cases: &[ToolCasePath]) -> Result<Vec<ToolJob>, OracleError> {
        match tool {
            Tool::Openapi => self.plan_openapi(cases),
            Tool::OpenapiMerge => {
                Ok(self.plan_cases(tool, cases, ToolCaseKind::Merge, &ToolWork::Merge))
            }
            Tool::Lint => self.plan_lint(),
            Tool::DiffTable => Ok(self.plan_diff_table()),
            Tool::Diff => Ok(self.plan_cases(tool, cases, ToolCaseKind::Diff, &ToolWork::Diff)),
            Tool::Bundle => {
                Ok(self.plan_cases(tool, cases, ToolCaseKind::Bundle, &ToolWork::Bundle))
            }
            Tool::CliConfig | Tool::EditorSchemas | Tool::BundleFetch => {
                self.plan_recorded(tool, cases)
            }
            Tool::Cli => {
                self.refuse_unplanned_recorded_calls(cases)?;

                Ok(self.plan_cases(tool, cases, ToolCaseKind::Cli, &ToolWork::Cli))
            }
        }
    }

    /// Whether the case at `path` is selected.
    pub(crate) fn selects(&self, path: &str) -> bool {
        self.case_glob.is_none_or(|glob| glob.matches(path))
    }

    /// The expected directory of the case at `path`.
    pub(crate) fn expected_directory(&self, path: &str) -> Utf8PathBuf {
        self.repository_root.join(EXPECTED_DIRECTORY).join(path)
    }

    /// The outcome of an answer: not ported, an internal error, or its files compared with
    /// `expected` or blessed in their place.
    fn outcome<Output>(
        &self,
        expected_directory: &Utf8Path,
        answer: SubjectAnswer<Output>,
        expected: Vec<NamedOutput>,
        actual_of: impl FnOnce(Output) -> Vec<NamedOutput>,
    ) -> Result<CaseOutcome, OracleError> {
        let actual = match answer {
            SubjectAnswer::NotPorted => return Ok(CaseOutcome::NotPorted),
            SubjectAnswer::InternalError { message } => {
                return Ok(CaseOutcome::InternalError(message));
            }
            SubjectAnswer::Ported(output) => actual_of(output),
        };

        Ok(match self.expected_files {
            ExpectedFilesUse::Compare => {
                CaseOutcome::Compared(compare_outputs(expected_directory, expected, actual)?)
            }
            ExpectedFilesUse::Bless => {
                CaseOutcome::Blessed(blessed_outputs(expected_directory, expected, actual))
            }
        })
    }

    /// One job of `work` per selected case of `kind`, in case order.
    fn plan_cases(
        &self,
        tool: Tool,
        cases: &[ToolCasePath],
        kind: ToolCaseKind,
        work: &ToolWork,
    ) -> Vec<ToolJob> {
        cases
            .iter()
            .filter(|case| case.kind == kind && self.selects(&case.path))
            .map(|case| ToolJob::new(tool, case.path.as_str(), work.clone()))
            .collect()
    }

    fn plan_openapi(&self, cases: &[ToolCasePath]) -> Result<Vec<ToolJob>, OracleError> {
        let mut jobs = Vec::new();

        for fixture in discover_fixtures(self.repository_root)? {
            if !self.selects(&fixture.path) {
                continue;
            }

            let planned = self.planned_apis(&fixture)?;

            for (api, compiled_ir) in planned.apis {
                let case = fixture.path.clone();
                let work = ToolWork::OpenapiFixture {
                    fixture: fixture.clone(),
                    api,
                    compiled_ir,
                };

                jobs.push(ToolJob::new(Tool::Openapi, case, work));
            }

            for api in planned.gone {
                let work = ToolWork::Removed {
                    files: self.openapi_files(&fixture.path, &api)?,
                };

                jobs.push(ToolJob::new(Tool::Openapi, fixture.path.clone(), work));
            }
        }

        jobs.extend(self.plan_cases(
            Tool::Openapi,
            cases,
            ToolCaseKind::Openapi,
            &ToolWork::OpenapiConverted,
        ));

        Ok(jobs)
    }

    /// The apis of `fixture` lint and openapi run for: those with an expected IR, or when blessing
    /// those this run compiles.
    fn planned_apis(&self, fixture: &Fixture) -> Result<PlannedApis, OracleError> {
        let expected = self.expected_api_names(fixture)?;

        if self.expected_files == ExpectedFilesUse::Compare {
            return Ok(PlannedApis {
                apis: expected.into_iter().map(|api| (api, None)).collect(),
                gone: Vec::new(),
            });
        }

        let unplanned = |problem: String| OracleError::Shape {
            path: fixture.directory.clone(),
            problem,
        };
        let compiled = match self.subject.compiled_irs(fixture) {
            SubjectAnswer::Ported(compiled) => compiled,
            SubjectAnswer::NotPorted => {
                return Err(unplanned("no subject compiles this fixture".to_owned()));
            }
            SubjectAnswer::InternalError { message } => return Err(unplanned(message)),
        };
        let gone = expected
            .into_iter()
            .filter(|api| !compiled.contains_key(api))
            .collect();

        Ok(PlannedApis {
            apis: compiled
                .into_iter()
                .map(|(api, ir)| (api, Some(ir)))
                .collect(),
            gone,
        })
    }

    /// The expected OpenAPI files of `api`.
    fn openapi_files(&self, case: &str, api: &str) -> Result<Vec<Utf8PathBuf>, OracleError> {
        let directory = self.expected_directory(case);
        let mut names = vec![format!("openapi/{api}.refusals.json")];

        files_below(
            &directory.join("openapi").join(api),
            &format!("openapi/{api}"),
            &mut names,
        )?;

        Ok(names.iter().map(|name| directory.join(name)).collect())
    }

    /// The api of `fixture` the job names, converted from `compiled_ir`, else from its expected IR.
    pub(crate) fn fixture_openapi_case(
        &self,
        fixture: &Fixture,
        api: &str,
        compiled_ir: Option<&str>,
    ) -> Result<CaseOutcome, OracleError> {
        let options = read_optional_json(&fixture.directory.join(OPENAPI_OPTIONS_FILE))?;
        let ir_path = self
            .expected_directory(&fixture.path)
            .join(format!("ir/{api}.json"));
        let ir = match compiled_ir {
            Some(text) => serde_json::from_str(text).map_err(|source| OracleError::Json {
                path: ir_path,
                source,
            })?,
            None => read_json(&ir_path)?,
        };

        self.openapi_case(&fixture.path, api, &ir, options.as_ref())
    }

    /// A converted OpenAPI case: the IR it holds, converted for the api its expected files name.
    pub(crate) fn converted_openapi_case(&self, case: &str) -> Result<CaseOutcome, OracleError> {
        let directory = self.repository_root.join(FIXTURES_DIRECTORY).join(case);
        let ir_path = directory.join(CONVERTED_IR_FILE);
        let ir = read_optional_json(&ir_path)?.ok_or_else(|| OracleError::Shape {
            path: ir_path.clone(),
            problem: "a converted OpenAPI case holds its IR".to_owned(),
        })?;
        let options = read_optional_json(&directory.join(OPENAPI_OPTIONS_FILE))?;
        let api = self.converted_api_name(case, &ir, &ir_path)?;

        self.openapi_case(case, &api, &ir, options.as_ref())
    }

    /// Each api of `fixture` with an expected IR, in api name order.
    fn expected_api_names(&self, fixture: &Fixture) -> Result<Vec<String>, OracleError> {
        let mut names = Vec::new();

        files_below(
            &self.expected_directory(&fixture.path).join("ir"),
            "ir",
            &mut names,
        )?;
        names.sort();

        Ok(names
            .iter()
            .filter_map(|name| {
                let api = name.strip_prefix("ir/")?.strip_suffix(".json")?;

                Some(api.to_owned())
            })
            .collect())
    }

    /// The api a converted case's expected files name: the one entry of its `openapi/`, else the
    /// IR's `api.id`.
    fn converted_api_name(
        &self,
        case: &str,
        ir: &JsonValue,
        ir_path: &Utf8Path,
    ) -> Result<String, OracleError> {
        let mut names = Vec::new();

        files_below(
            &self.expected_directory(case).join("openapi"),
            "openapi",
            &mut names,
        )?;

        let mut apis: Vec<&str> = names
            .iter()
            .filter_map(|name| {
                let below = name.strip_prefix("openapi/")?;

                below
                    .strip_suffix(".refusals.json")
                    .or_else(|| below.split_once('/').map(|(api, _)| api))
            })
            .collect();

        apis.sort_unstable();
        apis.dedup();

        if let [api] = apis.as_slice() {
            return Ok((*api).to_owned());
        }

        api_id(ir)
            .map(str::to_owned)
            .ok_or_else(|| OracleError::Shape {
                path: ir_path.to_owned(),
                problem: "the IR names no api id and the expected files no single api".to_owned(),
            })
    }

    fn openapi_case(
        &self,
        case: &str,
        api: &str,
        ir: &JsonValue,
        options: Option<&JsonValue>,
    ) -> Result<CaseOutcome, OracleError> {
        let directory = self.expected_directory(case);
        let refusals_name = format!("openapi/{api}.refusals.json");
        let mut expected = Vec::new();
        let mut document_names = Vec::new();

        files_below(
            &directory.join("openapi").join(api),
            &format!("openapi/{api}"),
            &mut document_names,
        )?;
        document_names.sort();

        for name in document_names
            .iter()
            .filter(|name| Utf8Path::new(name.as_str()).extension() == Some(YAML_EXTENSION))
        {
            expected.extend(expected_output(
                &directory,
                name,
                api_output_file(OutputKind::Openapi, api),
                OutputFormat::Yaml,
            )?);
        }

        expected.extend(expected_output(
            &directory,
            &refusals_name,
            api_output_file(OutputKind::OpenapiRefusals, api),
            OutputFormat::Json,
        )?);

        let actual_of = |answer: OpenApiAnswer| match answer {
            OpenApiAnswer::Documents(documents) => documents
                .into_iter()
                .map(|(document, text)| NamedOutput {
                    name: format!("openapi/{api}/{document}.yaml"),
                    file: api_output_file(OutputKind::Openapi, api),
                    format: OutputFormat::Yaml,
                    text,
                })
                .collect(),
            OpenApiAnswer::Refusals(refusals) => vec![json_output(
                refusals_name.clone(),
                api_output_file(OutputKind::OpenapiRefusals, api),
                &refusals,
            )],
        };

        self.outcome(
            &directory,
            self.subject.openapi(ir, options),
            expected,
            actual_of,
        )
    }

    pub(crate) fn merge_case(&self, case: &str) -> Result<CaseOutcome, OracleError> {
        let merge_case = read_merge_case(self.repository_root, case)?;
        let directory = self.expected_directory(case);
        let merged_name = "openapi-merge/merged.yaml";
        let refusals_name = "openapi-merge/refusals.json";
        let mut expected = Vec::new();

        expected.extend(expected_output(
            &directory,
            merged_name,
            output_file(OutputKind::Openapi),
            OutputFormat::Yaml,
        )?);
        expected.extend(expected_output(
            &directory,
            refusals_name,
            output_file(OutputKind::OpenapiRefusals),
            OutputFormat::Json,
        )?);

        let actual_of = |answer: OpenApiAnswer| match answer {
            OpenApiAnswer::Documents(documents) => documents
                .into_iter()
                .map(|(_, text)| NamedOutput {
                    name: merged_name.to_owned(),
                    file: output_file(OutputKind::Openapi),
                    format: OutputFormat::Yaml,
                    text,
                })
                .collect(),
            OpenApiAnswer::Refusals(refusals) => vec![json_output(
                refusals_name.to_owned(),
                output_file(OutputKind::OpenapiRefusals),
                &refusals,
            )],
        };

        self.outcome(
            &directory,
            self.subject.openapi_merge(&merge_case),
            expected,
            actual_of,
        )
    }

    fn plan_lint(&self) -> Result<Vec<ToolJob>, OracleError> {
        let mut jobs = Vec::new();

        for fixture in discover_fixtures(self.repository_root)? {
            if !self.selects(&fixture.path) {
                continue;
            }

            let planned = self.planned_apis(&fixture)?;

            for (api, _) in planned.apis {
                let case = fixture.path.clone();
                let work = ToolWork::Lint {
                    fixture: fixture.clone(),
                    api,
                };

                jobs.push(ToolJob::new(Tool::Lint, case, work));
            }

            for api in planned.gone {
                let file = self
                    .expected_directory(&fixture.path)
                    .join(format!("lint/{api}.json"));
                let work = ToolWork::Removed { files: vec![file] };

                jobs.push(ToolJob::new(Tool::Lint, fixture.path.clone(), work));
            }
        }

        Ok(jobs)
    }

    pub(crate) fn lint_case(
        &self,
        fixture: &Fixture,
        api: &str,
    ) -> Result<CaseOutcome, OracleError> {
        let directory = self.expected_directory(&fixture.path);
        let name = format!("lint/{api}.json");
        let file = api_output_file(OutputKind::Lint, api);
        let expected: Vec<NamedOutput> =
            expected_output(&directory, &name, file.clone(), OutputFormat::Json)?
                .into_iter()
                .collect();

        // An api the linter reports nothing for has no file.
        let actual_of = |diagnostics: JsonValue| {
            let is_empty = matches!(&diagnostics, JsonValue::Array(items) if items.is_empty());

            if is_empty {
                return Vec::new();
            }

            vec![json_output(name.clone(), file.clone(), &diagnostics)]
        };

        self.outcome(
            &directory,
            self.subject.lint(fixture, api),
            expected,
            actual_of,
        )
    }

    /// The global diff table, a job only when no glob selects cases.
    fn plan_diff_table(&self) -> Vec<ToolJob> {
        if self.case_glob.is_some() {
            return Vec::new();
        }

        vec![ToolJob::new(
            Tool::DiffTable,
            DIFF_TABLE_CASE,
            ToolWork::DiffTable,
        )]
    }

    pub(crate) fn diff_table_case(&self) -> Result<CaseOutcome, OracleError> {
        let directory = self.repository_root.join(EXPECTED_DIRECTORY);
        let file = output_file(OutputKind::DiffTable);
        let expected: Vec<NamedOutput> = expected_output(
            &directory,
            DIFF_TABLE_FILE,
            file.clone(),
            OutputFormat::Json,
        )?
        .into_iter()
        .collect();
        let actual_of = |table: JsonValue| {
            vec![json_output(
                DIFF_TABLE_FILE.to_owned(),
                file.clone(),
                &table,
            )]
        };

        self.outcome(&directory, self.subject.diff_table(), expected, actual_of)
    }

    pub(crate) fn diff_case(&self, case: &str) -> Result<CaseOutcome, OracleError> {
        let diff_case = read_diff_case(self.repository_root, case)?;
        let directory = self.expected_directory(case);
        let result_file = output_file(OutputKind::DiffResult);
        let report_file = output_file(OutputKind::DiffReport);
        let mut expected = Vec::new();

        expected.extend(expected_output(
            &directory,
            "diff/result.json",
            result_file.clone(),
            OutputFormat::Json,
        )?);
        expected.extend(expected_output(
            &directory,
            "diff/report.txt",
            report_file.clone(),
            OutputFormat::Lines,
        )?);

        let actual_of = |answer: crate::DiffAnswer| {
            vec![
                json_output(
                    "diff/result.json".to_owned(),
                    result_file.clone(),
                    &answer.result,
                ),
                NamedOutput {
                    name: "diff/report.txt".to_owned(),
                    file: report_file.clone(),
                    format: OutputFormat::Lines,
                    text: answer.report,
                },
            ]
        };

        self.outcome(
            &directory,
            self.subject.diff(&diff_case),
            expected,
            actual_of,
        )
    }

    pub(crate) fn bundle_case(&self, case: &str) -> Result<CaseOutcome, OracleError> {
        let bundle_case = read_bundle_case(self.repository_root, case)?;
        let directory = self.expected_directory(case);
        let mut expected = Vec::new();

        for (name, output, format) in BUNDLE_OUTPUTS {
            expected.extend(expected_output(
                &directory,
                name,
                output_file(output),
                format,
            )?);
        }

        let actual_of = |answer: BundleAnswer| match answer {
            BundleAnswer::Built {
                files,
                manifest,
                integrity,
                ustar,
            } => vec![
                json_output(
                    "bundle/files.json".to_owned(),
                    output_file(OutputKind::BundleFiles),
                    &files,
                ),
                NamedOutput {
                    name: "bundle/manifest.json".to_owned(),
                    file: output_file(OutputKind::BundleManifest),
                    format: OutputFormat::Manifest,
                    text: manifest,
                },
                NamedOutput {
                    name: "bundle/integrity.txt".to_owned(),
                    file: output_file(OutputKind::BundleIntegrity),
                    format: OutputFormat::Lines,
                    text: format!("{integrity}\n"),
                },
                json_output(
                    "bundle/ustar.json".to_owned(),
                    output_file(OutputKind::BundleUstar),
                    &ustar,
                ),
            ],
            BundleAnswer::Refused(refusals) => vec![json_output(
                "bundle/refusals.json".to_owned(),
                output_file(OutputKind::BundleRefusals),
                &refusals,
            )],
        };

        self.outcome(
            &directory,
            self.subject.bundle(&bundle_case),
            expected,
            actual_of,
        )
    }
}

/// The expected files of a bundle case, each with its output and format.
const BUNDLE_OUTPUTS: [(&str, OutputKind, OutputFormat); 5] = [
    (
        "bundle/files.json",
        OutputKind::BundleFiles,
        OutputFormat::Json,
    ),
    (
        "bundle/manifest.json",
        OutputKind::BundleManifest,
        OutputFormat::Manifest,
    ),
    (
        "bundle/integrity.txt",
        OutputKind::BundleIntegrity,
        OutputFormat::Lines,
    ),
    (
        "bundle/ustar.json",
        OutputKind::BundleUstar,
        OutputFormat::Json,
    ),
    (
        "bundle/refusals.json",
        OutputKind::BundleRefusals,
        OutputFormat::Json,
    ),
];

/// The JSON file at `path`, `None` when absent.
fn read_optional_json(path: &Utf8Path) -> Result<Option<JsonValue>, OracleError> {
    if !path.is_file() {
        return Ok(None);
    }

    read_json(path).map(Some)
}

/// The JSON file at `path`.
pub(crate) fn read_json<Shape: serde::de::DeserializeOwned>(
    path: &Utf8Path,
) -> Result<Shape, OracleError> {
    let text = std::fs::read_to_string(path).map_err(|source| OracleError::Read {
        path: path.to_owned(),
        source,
    })?;

    serde_json::from_str(&text).map_err(|source| OracleError::Json {
        path: path.to_owned(),
        source,
    })
}

/// The `api.id` of an IR.
fn api_id(ir: &JsonValue) -> Option<&str> {
    let JsonValue::Object(members) = ir else {
        return None;
    };

    let Some(JsonValue::Object(api)) = members.get("api") else {
        return None;
    };

    match api.get("id") {
        Some(JsonValue::String(id)) => Some(id),
        _ => None,
    }
}
