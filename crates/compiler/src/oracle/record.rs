//! One run of the compiler over a fixture, recorded half by half.

use std::sync::{Arc, Mutex};

use indexmap::IndexMap;
use seampact_diagnostics::{Diagnostic, InternalError, diagnostic_list_json};
use seampact_ir::{Direction, QueryWire, TypeUse};
use seampact_json::JsonValue;
use seampact_oracle::{ApiRecord, Fixture, HalfOutput, HalfRecord, RecordedCall};
use seampact_pipeline::{
    DraftIr, Half, PassError, TreeSchemaExampleIssue, TreeSchemaService, draft_delta,
};

use super::recorded_service::{
    CHECK_EXAMPLE, CHECK_TEXT_EXAMPLE, QUERY_WIRE, TYPE_USE, call_key, json_of,
};
use super::replay::issues_json;
use super::{CompileFailure, compile_fixture_watched};
use crate::PipelineResult;
use crate::half_watch::HalfWatch;
use crate::orchestrator::sorted;

/// The distinct schema service calls of one api, by their lookup key, in first call order.
type CallLog = Arc<Mutex<IndexMap<String, RecordedCall>>>;

/// What the halves and the schema service of each api of `fixture` did in one compile.
pub(super) fn record_fixture_halves(fixture: &Fixture) -> Result<Vec<ApiRecord>, CompileFailure> {
    let mut recorder = Recorder::default();
    let result = compile_fixture_watched(fixture, &mut recorder)?;

    Ok(recorder.into_records(&result)?)
}

#[derive(Debug, Default)]
struct Recorder {
    apis: IndexMap<String, ApiWatch>,
}

/// What one api has done so far.
#[derive(Debug, Default)]
struct ApiWatch {
    /// The draft the last half left, none before the first one.
    draft_after: Option<JsonValue>,
    halves: Vec<(Half, JsonValue, Vec<Diagnostic>)>,
    calls: CallLog,
}

impl HalfWatch for Recorder {
    fn watch_service(
        &mut self,
        api: &str,
        service: Box<dyn TreeSchemaService>,
    ) -> Box<dyn TreeSchemaService> {
        let calls = Arc::clone(&self.apis.entry(api.to_owned()).or_default().calls);

        Box::new(RecordingService {
            inner: service,
            calls,
        })
    }

    fn half_ran(
        &mut self,
        api: &str,
        half: Half,
        draft: &DraftIr,
        diagnostics: &[Diagnostic],
    ) -> Result<(), InternalError> {
        let watch = self.apis.entry(api.to_owned()).or_default();
        let before = match watch.draft_after.take() {
            Some(draft_before) => draft_before,
            None => DraftIr::new().to_json_value()?,
        };
        let after = draft.to_json_value()?;
        let delta = JsonValue::Object(draft_delta(&before, &after)?);

        watch.halves.push((half, delta, diagnostics.to_vec()));
        watch.draft_after = Some(after);

        Ok(())
    }
}

impl Recorder {
    /// The records, the diagnostics of each half in the order users see them.
    fn into_records(self, result: &PipelineResult) -> Result<Vec<ApiRecord>, InternalError> {
        self.apis
            .into_iter()
            .map(|(api, watch)| {
                let locations = result
                    .apis
                    .iter()
                    .find(|compiled| compiled.api == api)
                    .map(|compiled| &compiled.locations)
                    .ok_or_else(|| InternalError::new(format!("no result for the api {api}")))?;
                let halves = watch
                    .halves
                    .into_iter()
                    .map(|(half, delta, diagnostics)| {
                        let diagnostics = sorted(diagnostics, locations, &result.source_files)?;

                        Ok(HalfRecord {
                            half: half.as_str().to_owned(),
                            output: HalfOutput {
                                delta,
                                diagnostics: diagnostic_list_json(&diagnostics),
                            },
                        })
                    })
                    .collect::<Result<Vec<_>, InternalError>>()?;
                let schema_calls = locked(&watch.calls)?.values().cloned().collect();

                Ok(ApiRecord {
                    api,
                    halves,
                    schema_calls,
                })
            })
            .collect()
    }
}

fn locked(
    calls: &CallLog,
) -> Result<std::sync::MutexGuard<'_, IndexMap<String, RecordedCall>>, InternalError> {
    calls
        .lock()
        .map_err(|failure| InternalError::new(format!("the schema call log is lost: {failure}")))
}

/// A schema service that answers as `inner` does and logs each distinct call.
struct RecordingService {
    inner: Box<dyn TreeSchemaService>,
    calls: CallLog,
}

impl RecordingService {
    fn log(
        &self,
        method: &str,
        args: Vec<JsonValue>,
        answer: Option<JsonValue>,
    ) -> Result<(), PassError> {
        let key = call_key(method, args.clone());
        let mut calls = locked(&self.calls)?;

        match calls.get(&key) {
            Some(earlier) if earlier.answer != answer => Err(InternalError::new(format!(
                "the schema service answered {key} twice, differently"
            ))
            .into()),
            Some(_) => Ok(()),
            None => {
                let call = RecordedCall {
                    method: method.to_owned(),
                    args,
                    answer,
                };

                calls.insert(key, call);

                Ok(())
            }
        }
    }
}

impl TreeSchemaService for RecordingService {
    fn type_use(&self, pointer: &str, direction: Direction) -> Result<Option<TypeUse>, PassError> {
        let answer = self.inner.type_use(pointer, direction.clone())?;
        let args = vec![JsonValue::String(pointer.to_owned()), json_of(&direction)?];

        self.log(TYPE_USE, args, answer.as_ref().map(json_of).transpose()?)?;

        Ok(answer)
    }

    fn query_wire(&self, pointer: &str) -> Result<Option<QueryWire>, PassError> {
        let answer = self.inner.query_wire(pointer)?;
        let args = vec![JsonValue::String(pointer.to_owned())];

        self.log(QUERY_WIRE, args, answer.as_ref().map(json_of).transpose()?)?;

        Ok(answer)
    }

    fn check_example(
        &self,
        value: &JsonValue,
        schema_use: &TypeUse,
    ) -> Result<Vec<TreeSchemaExampleIssue>, PassError> {
        let issues = self.inner.check_example(value, schema_use)?;
        let args = vec![value.clone(), json_of(schema_use)?];

        self.log(CHECK_EXAMPLE, args, Some(issues_json(&issues)))?;

        Ok(issues)
    }

    fn check_text_example(
        &self,
        text: &str,
        schema_use: &TypeUse,
    ) -> Result<Vec<TreeSchemaExampleIssue>, PassError> {
        let issues = self.inner.check_text_example(text, schema_use)?;
        let args = vec![JsonValue::String(text.to_owned()), json_of(schema_use)?];

        self.log(CHECK_TEXT_EXAMPLE, args, Some(issues_json(&issues)))?;

        Ok(issues)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use camino::{Utf8Path, Utf8PathBuf};
    use seampact_oracle::{
        BlessSession, ExpectedFilesUse, FixtureGlob, Selection, Verdict, discover_fixtures,
        read_expected_files, run_oracle,
    };

    use crate::oracle::CompilerSubject;

    /// The fixture a new one is copied from: it has every half and schema calls.
    const SOURCE_FIXTURE: &str = "golden/bodies/contract";
    const NEW_FIXTURE: &str = "golden/zz-probe";

    struct Repository {
        _directory: tempfile::TempDir,
        root: Utf8PathBuf,
    }

    fn real_root() -> Utf8PathBuf {
        Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn write(path: &Utf8Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A repository with one fixture, copied from the source one, and no expected file for it.
    fn repository_with_a_new_fixture() -> Repository {
        let directory = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(directory.path().to_owned()).unwrap();

        for file in ["api.yaml", "workspace.yaml"] {
            let text =
                fs::read_to_string(real_root().join("fixtures").join(SOURCE_FIXTURE).join(file))
                    .unwrap();

            write(&root.join("fixtures").join(NEW_FIXTURE).join(file), &text);
        }

        for copied in [
            "scripts/oracle/differences.schema.json",
            "fixtures/expected/rule-coverage.json",
        ] {
            let text = fs::read_to_string(real_root().join(copied)).unwrap();

            write(&root.join(copied), &text);
        }
        write(
            &root.join("scripts/oracle/excluded.json"),
            r#"{ "fixtures": {}, "halves": {} }"#,
        );
        write(
            &root.join("fixtures/expected/differences.yaml"),
            "version: 1\ndifferences: []\n",
        );

        Repository {
            _directory: directory,
            root,
        }
    }

    fn run(root: &Utf8Path, expected_files: ExpectedFilesUse) -> Verdict {
        let selection = Selection {
            expected_files,
            fixture_glob: Some(FixtureGlob::new("golden/*")),
            ..Selection::default()
        };

        run_oracle(root, &selection, &CompilerSubject::default()).unwrap()
    }

    fn bless(root: &Utf8Path) {
        let verdict = run(root, ExpectedFilesUse::Bless);

        assert!(verdict.passed(), "{verdict}");

        BlessSession::default().write(verdict.blessed).unwrap();
    }

    fn expected_files_of(root: &Utf8Path, fixture_path: &str) -> BTreeMap<String, String> {
        let fixtures = discover_fixtures(root).unwrap();
        let fixture = fixtures
            .iter()
            .find(|fixture| fixture.path == fixture_path)
            .unwrap();

        read_expected_files(root, fixture)
            .unwrap()
            .into_iter()
            .collect()
    }

    /// The expected files of the halves and the schema calls of `api`.
    fn half_files_of(files: &BTreeMap<String, String>, api: &str) -> Vec<String> {
        let halves = format!("halves/{api}/");
        let calls = format!("schema-calls/{api}.json");

        files
            .keys()
            .filter(|name| name.starts_with(&halves) || **name == calls)
            .cloned()
            .collect()
    }

    fn rewrite(root: &Utf8Path, file: &str, from: &str, to: &str) {
        let path = root.join("fixtures").join(NEW_FIXTURE).join(file);
        let text = fs::read_to_string(&path).unwrap();

        assert!(text.contains(from), "{file} holds no {from}");
        fs::write(path, text.replace(from, to)).unwrap();
    }

    #[test]
    fn a_new_fixture_gets_the_halves_and_schema_calls_of_the_one_it_copies() {
        let repository = repository_with_a_new_fixture();

        bless(&repository.root);

        let blessed = expected_files_of(&repository.root, NEW_FIXTURE);
        let source = expected_files_of(&real_root(), SOURCE_FIXTURE);

        assert_eq!(half_files_of(&blessed, "notes").len(), 7);
        assert_eq!(blessed, source);

        let compared = run(&repository.root, ExpectedFilesUse::Compare);

        assert!(compared.passed(), "{compared}");
        assert!(compared.service_calls.unwrap().total > 0);
    }

    #[test]
    fn a_renamed_api_loses_the_halves_of_its_old_name() {
        let repository = repository_with_a_new_fixture();

        bless(&repository.root);
        rewrite(&repository.root, "workspace.yaml", "notes", "memos");
        rewrite(&repository.root, "api.yaml", "notes", "memos");
        bless(&repository.root);

        let blessed = expected_files_of(&repository.root, NEW_FIXTURE);

        assert_eq!(half_files_of(&blessed, "notes"), Vec::<String>::new());
        assert_eq!(half_files_of(&blessed, "memos").len(), 7);
    }

    #[test]
    fn an_api_that_stops_compiling_can_be_blessed_and_loses_its_halves() {
        let repository = repository_with_a_new_fixture();

        // The expected files a fixture that compiled left behind.
        for (name, text) in expected_files_of(&real_root(), SOURCE_FIXTURE) {
            let directory = repository.root.join("fixtures/expected").join(NEW_FIXTURE);

            write(&directory.join(name), &text);
        }

        rewrite(
            &repository.root,
            "api.yaml",
            "kind: product",
            "kind: nonsense",
        );
        bless(&repository.root);

        let blessed = expected_files_of(&repository.root, NEW_FIXTURE);
        let compared = run(&repository.root, ExpectedFilesUse::Compare);

        assert_eq!(half_files_of(&blessed, "notes"), Vec::<String>::new());
        assert!(compared.passed(), "{compared}");
    }
}
