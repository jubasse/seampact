//! The answers of `git` about the workspace.

use std::process::Command;

use camino::Utf8Path;

/// What `git <arguments>` prints at `workspace_root`, `None` when git cannot run or fails.
pub fn git_output(workspace_root: &Utf8Path, arguments: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(workspace_root)
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    String::from_utf8(output.stdout).ok()
}
