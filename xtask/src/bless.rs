//! What `cargo xtask oracle --bless` adds to a run: it starts from committed expected files, writes
//! what passing runs produce until one changes nothing, and says what changed and what the oracle
//! leaves out.

use anyhow::{Context, ensure};
use camino::Utf8Path;
use seampact_compiler::oracle::HALVES_IN_A_RUN;
use seampact_oracle::{BlessSession, BlessSummary, OracleError, read_excluded};

use crate::git::git_output;
use crate::oracle::OracleOutcome;

/// The directory a bless writes to.
const EXPECTED_DIRECTORY: &str = "fixtures/expected";

/// The runs a bless may take, the last one changing nothing: a change can move one half a run,
/// then the tools read what the halves wrote.
const MOST_BLESS_RUNS: usize = HALVES_IN_A_RUN + 3;

/// The uncommitted paths a refusal names, so its message stays short.
const NAMED_CHANGES: usize = 5;

/// Refuses to bless over uncommitted changes of the expected files, which the bless would mix with
/// its own and `git restore` could no longer set apart.
///
/// # Errors
///
/// When a file under `fixtures/expected/` is uncommitted, or `git` does not answer.
pub fn refuse_uncommitted_expected_files(workspace_root: &Utf8Path) -> anyhow::Result<()> {
    let status = git_output(
        workspace_root,
        &[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            EXPECTED_DIRECTORY,
        ],
    )
    .context("`git status` did not answer: a bless checks that fixtures/expected is committed")?;
    let changes: Vec<&str> = status.lines().collect();
    let named: Vec<&str> = changes.iter().take(NAMED_CHANGES).copied().collect();

    ensure!(
        changes.is_empty(),
        "{EXPECTED_DIRECTORY} holds {} uncommitted change(s), commit or restore them before a bless:\n{}",
        changes.len(),
        named.join("\n")
    );

    Ok(())
}

/// How a bless ended: the expected files hold what it wrote only when it settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlessEnding {
    /// The last of `runs` runs changed nothing; `summary` is against the start.
    Settled { runs: usize, summary: BlessSummary },
    /// A run did not pass.
    NotPassing,
    /// Run `run` left the files as they were after run `repeated_run`, 0 being the start.
    Looped {
        run: usize,
        repeated_run: usize,
        last_run: BlessSummary,
    },
    /// The last run allowed still changed files.
    NotSettled { last_run: BlessSummary },
}

/// Writes what `run` blesses until a run changes nothing, in at most [`MOST_BLESS_RUNS`] runs and
/// only while each run leaves files never seen before; any other ending, an error included, puts
/// every file back.
///
/// One run is not enough: a tool reads expected files that the same bless writes, the compiler's
/// IR among them.
///
/// # Errors
///
/// As `run`, or when an expected file cannot be written or put back.
pub fn bless_until_settled(
    run: impl FnMut() -> Result<OracleOutcome, OracleError>,
) -> anyhow::Result<BlessEnding> {
    let mut session = BlessSession::default();
    let ending = run_until_settled(&mut session, run);

    if !matches!(ending, Ok(BlessEnding::Settled { .. })) {
        session.put_back().with_context(|| {
            let cause = ending
                .as_ref()
                .err()
                .map_or_else(String::new, |error| format!(" after: {error}"));

            format!(
                "cannot put {EXPECTED_DIRECTORY} back{cause}; run `git restore {EXPECTED_DIRECTORY}` and remove its untracked files"
            )
        })?;
    }

    Ok(ending?)
}

fn run_until_settled(
    session: &mut BlessSession,
    mut run: impl FnMut() -> Result<OracleOutcome, OracleError>,
) -> Result<BlessEnding, OracleError> {
    let mut runs = 1;
    // What the files held after each run, the start first.
    let mut seen_states = vec![session.state()?];

    loop {
        let Some(written) = run()?.write_blessed(session)? else {
            return Ok(BlessEnding::NotPassing);
        };

        if written.changes_nothing() {
            return Ok(BlessEnding::Settled {
                runs,
                summary: session.summary()?,
            });
        }

        let state = session.state()?;

        if let Some(repeated_run) = seen_states.iter().position(|seen| *seen == state) {
            return Ok(BlessEnding::Looped {
                run: runs,
                repeated_run,
                last_run: written,
            });
        }

        seen_states.push(state);

        if runs == MOST_BLESS_RUNS {
            return Ok(BlessEnding::NotSettled { last_run: written });
        }

        runs += 1;
    }
}

/// The lines that say how a bless ended, with the counts of `scripts/oracle/excluded.json`.
///
/// # Errors
///
/// When the exclusions cannot be read.
pub fn ending_lines(workspace_root: &Utf8Path, ending: BlessEnding) -> anyhow::Result<String> {
    let excluded = read_excluded(workspace_root)?;
    let summary = match ending {
        BlessEnding::Settled { runs, summary } => {
            format!("bless: {}, settled after {runs} runs", counts(summary))
        }
        BlessEnding::NotPassing => {
            "bless: every expected file left as it was, a run does not pass".to_owned()
        }
        BlessEnding::Looped {
            run,
            repeated_run,
            last_run,
        } => format!(
            "bless: every expected file put back as it was: a loop, run {run} left the files as they were after run {repeated_run} ({}), and a tool whose outputs loop is a defect",
            counts(last_run)
        ),
        BlessEnding::NotSettled { last_run } => format!(
            "bless: every expected file put back as it was: run {MOST_BLESS_RUNS} still changed files ({}), and a tool that never settles is a defect",
            counts(last_run)
        ),
    };

    Ok(format!(
        "{summary}\nbless: excluded, left as they are: {} fixtures, {} halves",
        excluded.fixtures.len(),
        excluded.halves.len()
    ))
}

fn counts(summary: BlessSummary) -> String {
    format!(
        "{} added, {} changed, {} removed, {} unchanged",
        summary.added, summary.changed, summary.removed, summary.unchanged
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use camino::Utf8PathBuf;
    use seampact_oracle::BlessedFile;

    use super::*;

    /// A repository with one committed expected file.
    fn committed_repository() -> (tempfile::TempDir, Utf8PathBuf) {
        let temporary = tempfile::tempdir().unwrap();
        let root = Utf8PathBuf::from_path_buf(temporary.path().to_owned()).unwrap();

        fs::create_dir_all(root.join(EXPECTED_DIRECTORY)).unwrap();
        fs::write(root.join(EXPECTED_DIRECTORY).join("ir.json"), "{}\n").unwrap();

        git(&root, &["init", "--quiet"]);
        git(&root, &["add", "."]);
        git(&root, &["commit", "--quiet", "--message", "expected"]);

        (temporary, root)
    }

    fn git(root: &Utf8Path, arguments: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=bless", "-c", "user.email=bless@invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(arguments)
            .current_dir(root)
            .status()
            .unwrap();

        assert!(status.success(), "git {arguments:?}");
    }

    #[test]
    fn a_committed_tree_is_blessed_whatever_changed_outside_the_expected_files() {
        let (_temporary, root) = committed_repository();

        fs::write(root.join("source.rs"), "").unwrap();

        refuse_uncommitted_expected_files(&root).unwrap();
    }

    #[test]
    fn a_changed_or_new_expected_file_refuses_the_bless_naming_it() {
        for (file, text) in [("ir.json", "[]\n"), ("new/ir.json", "{}\n")] {
            let (_temporary, root) = committed_repository();
            let path = root.join(EXPECTED_DIRECTORY).join(file);

            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();

            let refusal = refuse_uncommitted_expected_files(&root)
                .unwrap_err()
                .to_string();

            assert!(refusal.contains(file), "{refusal}");
        }
    }

    #[test]
    fn a_directory_git_cannot_answer_for_is_not_blessed() {
        let temporary = tempfile::tempdir().unwrap();
        let missing = Utf8PathBuf::from_path_buf(temporary.path().join("missing")).unwrap();

        assert!(refuse_uncommitted_expected_files(&missing).is_err());
    }

    /// What the one file of a fake bless holds after its runs, run number `n` blessing the `n`th
    /// of `contents` and failing where there is `None`.
    fn bless_in_turn(contents: &[Option<&str>]) -> (anyhow::Result<BlessEnding>, usize, String) {
        let temporary = tempfile::tempdir().unwrap();
        let file = Utf8PathBuf::from_path_buf(temporary.path().join("ir.json")).unwrap();
        let mut runs = 0;

        fs::write(&file, "start").unwrap();

        let ending = bless_until_settled(|| {
            let content = contents[runs];
            let problems = content.map_or_else(|| vec!["not ported".to_owned()], |_| Vec::new());

            runs += 1;

            Ok(OracleOutcome::of_tool_bless(
                vec![BlessedFile {
                    path: file.clone(),
                    content: Some(content.unwrap_or("failed run").into()),
                }],
                problems,
            ))
        });

        (ending, runs, fs::read_to_string(&file).unwrap())
    }

    #[test]
    fn a_bless_runs_again_until_a_run_changes_nothing() {
        let (ending, runs, held) = bless_in_turn(&[
            Some("read the old IR"),
            Some("read the new IR"),
            Some("read the new IR"),
        ]);

        assert_eq!(runs, 3);
        assert_eq!(held, "read the new IR");
        assert_eq!(
            ending.unwrap(),
            BlessEnding::Settled {
                runs: 3,
                summary: BlessSummary {
                    changed: 1,
                    ..BlessSummary::default()
                },
            }
        );
    }

    #[test]
    fn a_change_that_moves_one_level_a_run_settles_past_three_runs() {
        let (ending, runs, held) =
            bless_in_turn(&[Some("one"), Some("two"), Some("three"), Some("three")]);

        assert_eq!(runs, 4);
        assert_eq!(held, "three");
        assert!(matches!(ending.unwrap(), BlessEnding::Settled { .. }));
    }

    #[test]
    fn a_bless_that_comes_back_to_a_state_it_left_stops_there_and_puts_every_file_back() {
        for (contents, repeated_run) in [
            (["one", "two", "one"].as_slice(), 1),
            (["one", "start"].as_slice(), 0),
        ] {
            let contents: Vec<Option<&str>> = contents.iter().copied().map(Some).collect();

            let (ending, runs, held) = bless_in_turn(&contents);
            let ending = ending.unwrap();

            assert_eq!(runs, contents.len(), "{contents:?}");
            assert_eq!(held, "start", "{contents:?}");
            assert!(
                matches!(ending, BlessEnding::Looped { repeated_run: found, .. } if found == repeated_run),
                "{contents:?}: {ending:?}"
            );
        }
    }

    #[test]
    fn a_bless_that_never_settles_puts_every_file_back() {
        let texts: Vec<String> = (0..MOST_BLESS_RUNS).map(|run| run.to_string()).collect();
        let contents: Vec<Option<&str>> = texts.iter().map(|text| Some(text.as_str())).collect();

        let (ending, runs, held) = bless_in_turn(&contents);

        assert_eq!(runs, MOST_BLESS_RUNS);
        assert_eq!(held, "start");
        assert!(matches!(ending.unwrap(), BlessEnding::NotSettled { .. }));
    }

    #[test]
    fn a_later_run_that_does_not_pass_puts_back_what_the_earlier_one_wrote() {
        let (ending, runs, held) = bless_in_turn(&[Some("one"), None]);

        assert_eq!(runs, 2);
        assert_eq!(held, "start");
        assert_eq!(ending.unwrap(), BlessEnding::NotPassing);
    }

    #[test]
    fn a_later_run_that_errs_puts_back_what_the_earlier_one_wrote() {
        let temporary = tempfile::tempdir().unwrap();
        let file = Utf8PathBuf::from_path_buf(temporary.path().join("ir.json")).unwrap();
        let mut runs = 0;

        fs::write(&file, "start").unwrap();

        let ending = bless_until_settled(|| {
            runs += 1;

            if runs > 1 {
                return Err(OracleError::WorkerPanicked);
            }

            Ok(OracleOutcome::of_tool_bless(
                vec![BlessedFile {
                    path: file.clone(),
                    content: Some("one".into()),
                }],
                Vec::new(),
            ))
        });

        assert!(ending.is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "start");
    }
}
