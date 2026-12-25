//! The paths a change touches, from git.

use std::process::Command;

use anyhow::Context;
use camino::Utf8Path;

/// The paths changed on `head` since it left `base`, repository-relative.
///
/// A rename is read as a deletion and an addition, so both of its paths count as touched.
pub fn touched_paths(
    workspace_root: &Utf8Path,
    base: &str,
    head: &str,
) -> anyhow::Result<Vec<String>> {
    let range = format!("{base}...{head}");
    let output = Command::new("git")
        .args(["diff", "--name-only", "--no-renames", "-z", &range, "--"])
        .current_dir(workspace_root)
        .output()
        .context("cannot start git")?;

    anyhow::ensure!(
        output.status.success(),
        "git diff {range} failed: {}; fetch the base commit (a full clone, or fetch-depth: 0)",
        String::from_utf8_lossy(&output.stderr).trim()
    );

    let listing =
        String::from_utf8(output.stdout).context("git listed a path that is not UTF-8")?;

    Ok(listing
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect())
}
