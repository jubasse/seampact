//! The oracle task: the harness of `seampact-oracle` run with the compiler subject, and beside it
//! the tool runs with the CLI's tool subject.

use std::fmt;
use std::num::NonZeroUsize;
use std::thread;
use std::time::Duration;

use camino::Utf8Path;
use seampact_cli::oracle::CliToolSubject;
use seampact_compiler::oracle::CompilerSubject;
use seampact_json::JsonValue;
use seampact_oracle::{
    BlessSession, BlessSummary, Compilation, Fixture, HalfInput, HalfOutput, OracleError,
    OracleSubject, RecordedCall, RuleIdRegistry, Selection, SubjectAnswer, Tool, ToolSelection,
    ToolVerdict, Verdict, WORKER_STACK_BYTES, run_oracle, run_tools, thread_cap_from_environment,
};

use crate::outcome::{StepOutcome, StepReport};
use crate::prerequisite::missing_node_modules_problem;

const ORACLE_STEP: &str = "oracle";

/// The subject while no compiler crate is plugged in: every answer is not ported.
struct NothingPortedSubject;

impl OracleSubject for NothingPortedSubject {
    fn compile(&self, _fixture: &Fixture) -> SubjectAnswer<Compilation> {
        SubjectAnswer::NotPorted
    }

    fn run_half(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _half: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<HalfOutput> {
        SubjectAnswer::NotPorted
    }

    fn replay_schema_calls(
        &self,
        _fixture: &Fixture,
        _api: &str,
        _input: &HalfInput<'_>,
        _calls: &[RecordedCall],
    ) -> SubjectAnswer<Vec<Option<JsonValue>>> {
        SubjectAnswer::NotPorted
    }

    fn rule_id_registry(&self) -> RuleIdRegistry {
        RuleIdRegistry::empty()
    }
}

/// The manifest whose presence means a compiler crate exists and its subject must be plugged in.
const COMPILER_MANIFEST: &str = "crates/compiler/Cargo.toml";

/// The compiler the oracle checks: the one place a compiler crate plugs its subject in, `None`
/// until it does.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the plug point stays an Option: the gate refuses a compiler crate with no subject"
)]
fn compiler_subject() -> Option<Box<dyn OracleSubject>> {
    Some(Box::new(CompilerSubject::default()))
}

/// Why the oracle cannot vouch for the workspace: a compiler crate exists and no subject is
/// plugged into [`compiler_subject`], so every fixture would pass as not ported.
fn unplugged_compiler_problem(
    workspace_root: &Utf8Path,
    plugged_subject: Option<&dyn OracleSubject>,
) -> Option<&'static str> {
    if plugged_subject.is_none() && workspace_root.join(COMPILER_MANIFEST).exists() {
        return Some(
            "compiler crate present but no subject plugged in: return it from compiler_subject in xtask/src/oracle.rs",
        );
    }

    None
}

/// The seconds one fixture may take unless `--time-limit` says otherwise.
const DEFAULT_FIXTURE_TIME_LIMIT: Duration = Duration::from_secs(120);

/// Names the fixture that passed the limit and ends the run: a subject that hangs never returns.
#[expect(
    clippy::exit,
    reason = "a subject that hangs never returns: the watcher thread can only end the process"
)]
fn stop_on_time_limit(fixture: &str, limit: Duration) {
    eprintln!("{}", time_limit_message(fixture, limit));

    std::process::exit(1);
}

/// What the watcher says before it ends the process, a bless with nothing put back.
fn time_limit_message(fixture: &str, limit: Duration) -> String {
    format!(
        "{ORACLE_STEP}: fixture {fixture} ran past the {} s limit of one fixture: stopping\n{ORACLE_STEP}: after a --bless, run `git restore fixtures/expected` and remove its untracked files",
        limit.as_secs()
    )
}

/// Every fixture, every output, the default time limit.
pub fn default_selection() -> Selection {
    Selection {
        fixture_time_limit: Some(DEFAULT_FIXTURE_TIME_LIMIT),
        on_time_limit: Some(stop_on_time_limit),
        ..Selection::default()
    }
}

/// How much of the failing files a run lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MismatchListing {
    /// The first mismatch only, as the verdict prints it.
    #[default]
    FirstOnly,
    /// Every failing file of every failing fixture, after the verdict.
    EveryFile,
}

/// What one oracle task compares: the compiler's selection, and the one tool when `--tool` names
/// it (the compiler is then left out).
#[derive(Debug, Clone, Default)]
pub struct OracleRequest {
    /// The fixtures, the half and the time limit of the compiler run; the glob also selects the
    /// tool cases.
    pub selection: Selection,
    /// The one tool run alone.
    pub tool: Option<Tool>,
    /// What the run lists of its failing files.
    pub listing: MismatchListing,
}

/// The verdicts of one oracle task: the compiler's when it ran, the tools' when they ran.
#[derive(Debug, Clone, Default)]
pub struct OracleOutcome {
    compiler: Option<Verdict>,
    tools: Option<ToolVerdict>,
}

impl OracleOutcome {
    /// Whether every verdict passes.
    pub fn passed(&self) -> bool {
        self.compiler.as_ref().is_none_or(Verdict::passed)
            && self.tools.as_ref().is_none_or(ToolVerdict::passed)
    }
}

impl OracleOutcome {
    /// Writes through `session` the expected files the compiler and tool runs of a bless produced,
    /// none at all unless every verdict passes; `None` when nothing was written for that reason.
    ///
    /// # Errors
    ///
    /// As [`BlessSession::write`].
    pub fn write_blessed(
        &mut self,
        session: &mut BlessSession,
    ) -> Result<Option<BlessSummary>, OracleError> {
        if !self.passed() {
            return Ok(None);
        }

        let compiler = self
            .compiler
            .iter_mut()
            .flat_map(|verdict| verdict.blessed.drain(..));
        let tools = self
            .tools
            .iter_mut()
            .flat_map(|verdict| verdict.blessed.drain(..));

        session.write(compiler.chain(tools).collect()).map(Some)
    }

    /// Every failing file of every failing fixture, the compiler's then the tools', capped per
    /// fixture and per file; empty when nothing fails.
    pub fn failing_files_listing(&self) -> String {
        let compiler = self.compiler.as_ref().map(|verdict| &verdict.failing_files);
        let tools = self.tools.as_ref().map(|verdict| &verdict.failing_files);

        [compiler, tools]
            .into_iter()
            .flatten()
            .map(ToString::to_string)
            .collect()
    }
}

#[cfg(test)]
impl OracleOutcome {
    /// What a tool run of a bless gives: the files to write and the problems that fail it.
    pub(crate) fn of_tool_bless(
        blessed: Vec<seampact_oracle::BlessedFile>,
        problems: Vec<String>,
    ) -> Self {
        Self {
            compiler: None,
            tools: Some(ToolVerdict {
                blessed,
                problems,
                ..ToolVerdict::default()
            }),
        }
    }
}

impl fmt::Display for OracleOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verdicts: Vec<String> = [
            self.compiler.as_ref().map(ToString::to_string),
            self.tools.as_ref().map(ToString::to_string),
        ]
        .into_iter()
        .flatten()
        .collect();

        write!(formatter, "{}", verdicts.join("\n"))
    }
}

/// Runs the oracle on `request` and gives its verdicts: the compiler, then every tool; one tool
/// alone with `--tool`; the compiler alone with `--half`.
///
/// # Errors
///
/// A usage error when the selection matches nothing; otherwise when a repository file cannot be
/// read or is invalid.
pub fn run_oracle_task(
    workspace_root: &Utf8Path,
    request: &OracleRequest,
) -> Result<OracleOutcome, OracleError> {
    let thread_cap = thread_cap_from_environment()?;
    let tool_selection = ToolSelection {
        tool: request.tool,
        case_glob: request.selection.fixture_glob.clone(),
        expected_files: request.selection.expected_files,
    };

    if request.tool.is_some() {
        let tools = run_tools(workspace_root, &tool_selection, &CliToolSubject, thread_cap)?;

        refuse_empty_tool_run(&tools)?;

        return Ok(OracleOutcome {
            compiler: None,
            tools: Some(tools),
        });
    }

    if request.selection.half.is_some() {
        return Ok(OracleOutcome {
            compiler: Some(run_compiler(workspace_root, &request.selection)?),
            tools: None,
        });
    }

    let (compiler, tools) =
        run_compiler_beside_tools(workspace_root, request, &tool_selection, thread_cap);
    let tools = tools?;

    // A glob may select tool cases only: the compiler's usage error stands when it selects none.
    let compiler = match compiler {
        Ok(verdict) => Some(verdict),
        Err(error) if error.is_usage() && tools.cases() > 0 => None,
        Err(error) => return Err(error),
    };

    Ok(OracleOutcome {
        compiler,
        tools: Some(tools),
    })
}

fn run_compiler(workspace_root: &Utf8Path, selection: &Selection) -> Result<Verdict, OracleError> {
    match compiler_subject() {
        Some(subject) => run_oracle(workspace_root, selection, &*subject),
        None => run_oracle(workspace_root, selection, &NothingPortedSubject),
    }
}

/// What the compiler run gave.
type CompilerRun = Result<Verdict, OracleError>;

/// What the tool runs gave.
type ToolsRun = Result<ToolVerdict, OracleError>;

/// The compiler run and the tool runs at the same time, within `thread_cap` threads: the compiler
/// runs on the caller's thread and counts as one, so the tools get the others (at least one). The
/// tools are coordinated from a thread of their own that waits while its workers run. A tools
/// thread that cannot start or panics is the tools' error.
fn run_compiler_beside_tools(
    workspace_root: &Utf8Path,
    request: &OracleRequest,
    tool_selection: &ToolSelection,
    thread_cap: NonZeroUsize,
) -> (CompilerRun, ToolsRun) {
    let tool_threads =
        NonZeroUsize::new(thread_cap.get().saturating_sub(1)).unwrap_or(NonZeroUsize::MIN);

    thread::scope(|scope| {
        let tools_thread = thread::Builder::new()
            .name("oracle-tools".to_owned())
            .stack_size(WORKER_STACK_BYTES)
            .spawn_scoped(scope, || {
                run_tools(
                    workspace_root,
                    tool_selection,
                    &CliToolSubject,
                    tool_threads,
                )
            });
        let compiler = run_compiler(workspace_root, &request.selection);
        let tools = tools_thread
            .map_err(|source| OracleError::Thread { source })
            .and_then(|tools_thread| tools_thread.join().map_err(|_| OracleError::WorkerPanicked))
            .and_then(|tools| tools);

        (compiler, tools)
    })
}

fn refuse_empty_tool_run(tools: &ToolVerdict) -> Result<(), OracleError> {
    if tools.cases() > 0 {
        return Ok(());
    }

    Err(OracleError::Usage {
        problem: "the glob matches no case of the tool".to_owned(),
    })
}

/// The oracle step of the gate: every fixture, the verdict kept in the report, then the outcome.
pub fn oracle_gate_step(workspace_root: &Utf8Path) -> StepReport {
    let subject = compiler_subject();

    if let Some(problem) = missing_node_modules_problem(workspace_root) {
        return StepReport::failed_with(ORACLE_STEP, &format!("{ORACLE_STEP}: {problem}"));
    }

    if let Some(problem) = unplugged_compiler_problem(workspace_root, subject.as_deref()) {
        return StepReport::failed_with(ORACLE_STEP, &format!("{ORACLE_STEP}: {problem}"));
    }

    let request = OracleRequest {
        selection: default_selection(),
        tool: None,
        listing: MismatchListing::FirstOnly,
    };

    match run_oracle_task(workspace_root, &request) {
        Ok(verdict) => {
            let outcome = if verdict.passed() {
                StepOutcome::Passed { step: ORACLE_STEP }
            } else {
                StepOutcome::Failed { step: ORACLE_STEP }
            };

            StepReport {
                outcome,
                stdout: format!("{verdict}\n"),
                stderr: String::new(),
            }
        }
        Err(error) => StepReport::failed_with(ORACLE_STEP, &format!("{ORACLE_STEP}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use camino::Utf8PathBuf;
    use seampact_oracle::BlessedFile;

    use super::*;

    fn scratch_workspace(name: &str, with_compiler_crate: &[&str]) -> Utf8PathBuf {
        let directory = Utf8PathBuf::from_path_buf(std::env::temp_dir())
            .unwrap()
            .join(format!("xtask-oracle-{name}-{}", std::process::id()));

        for file in with_compiler_crate {
            let path = directory.join(file);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }

        fs::create_dir_all(&directory).unwrap();

        directory
    }

    #[test]
    fn a_run_cut_by_the_time_limit_says_how_to_restore_the_expected_files() {
        let message = time_limit_message("golden/one", Duration::from_secs(5));

        assert!(message.contains("golden/one"), "{message}");
        assert!(
            message.contains("git restore fixtures/expected"),
            "{message}"
        );
    }

    #[test]
    fn no_subject_is_fine_while_there_is_no_compiler_crate() {
        let workspace = scratch_workspace("absent", &[]);

        assert_eq!(unplugged_compiler_problem(&workspace, None), None);

        fs::remove_dir_all(&workspace).unwrap();
    }

    #[test]
    fn no_subject_fails_once_the_compiler_crate_exists() {
        let workspace = scratch_workspace("present", &[COMPILER_MANIFEST]);

        let problem = unplugged_compiler_problem(&workspace, None);

        fs::remove_dir_all(&workspace).unwrap();

        assert!(
            problem.is_some_and(|problem| problem.contains("no subject plugged in")),
            "{problem:?}"
        );
    }

    fn blessing_outcome(directory: &Utf8Path, tool_problems: &[&str]) -> OracleOutcome {
        let compiler = Verdict {
            blessed: vec![blessed_file(directory, "compiler.json")],
            ..Verdict::default()
        };
        let tools = ToolVerdict {
            blessed: vec![blessed_file(directory, "tool.json")],
            problems: tool_problems.iter().copied().map(str::to_owned).collect(),
            ..ToolVerdict::default()
        };

        OracleOutcome {
            compiler: Some(compiler),
            tools: Some(tools),
        }
    }

    fn blessed_file(directory: &Utf8Path, name: &str) -> BlessedFile {
        BlessedFile {
            path: directory.join(name),
            content: Some(b"{}\n".to_vec()),
        }
    }

    #[test]
    fn one_case_without_output_leaves_every_expected_file_unwritten() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = Utf8Path::from_path(temporary.path()).unwrap();
        let mut outcome = blessing_outcome(directory, &["cannot bless lint case a: not ported"]);

        let written = outcome.write_blessed(&mut BlessSession::default()).unwrap();

        assert_eq!(written, None);
        assert!(!directory.join("compiler.json").exists());
        assert!(!directory.join("tool.json").exists());
    }

    #[test]
    fn a_passing_bless_writes_the_files_of_both_runs() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = Utf8Path::from_path(temporary.path()).unwrap();
        let mut outcome = blessing_outcome(directory, &[]);

        let summary = outcome
            .write_blessed(&mut BlessSession::default())
            .unwrap()
            .unwrap();

        assert_eq!(summary.added, 2);
        assert!(directory.join("compiler.json").exists());
        assert!(directory.join("tool.json").exists());
    }

    #[test]
    fn a_plugged_subject_passes_with_the_compiler_crate() {
        let workspace = scratch_workspace("plugged", &[COMPILER_MANIFEST]);

        let problem = unplugged_compiler_problem(&workspace, Some(&NothingPortedSubject));

        fs::remove_dir_all(&workspace).unwrap();

        assert_eq!(problem, None);
    }
}
