//! What `cargo xtask oracle --bless` adds to a run: it starts from committed expected files, writes
//! what a passing run produced and says what changed and what the oracle leaves out.

use anyhow::{Context, ensure};
use camino::Utf8Path;
use seampact_oracle::{BlessSummary, read_excluded};

use crate::git::git_output;
use crate::oracle::OracleOutcome;

/// The directory a bless writes to.
const EXPECTED_DIRECTORY: &str = "fixtures/expected";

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

/// Writes what a passing run produced and gives the lines that say so, with the counts of
/// `scripts/oracle/excluded.json`; a run that does not pass writes nothing.
///
/// # Errors
///
/// When an expected file cannot be written or the exclusions cannot be read.
pub fn write_bless(
    workspace_root: &Utf8Path,
    outcome: &mut OracleOutcome,
) -> anyhow::Result<String> {
    let written = outcome.write_blessed()?;
    let excluded = read_excluded(workspace_root)?;
    let summary = written.map_or_else(
        || "bless: nothing written, the run does not pass".to_owned(),
        summary_line,
    );

    Ok(format!(
        "{summary}\nbless: excluded, left as they are: {} fixtures, {} halves",
        excluded.fixtures.len(),
        excluded.halves.len()
    ))
}

fn summary_line(summary: BlessSummary) -> String {
    format!(
        "bless: {} added, {} changed, {} removed, {} unchanged",
        summary.added, summary.changed, summary.removed, summary.unchanged
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use camino::Utf8PathBuf;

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
}
