//! The release build of the `seampact` binary.

use std::process::Command;

use camino::{Utf8Path, Utf8PathBuf};

/// Builds `seampact` in release mode with the default features and answers its path.
pub fn build_release_binary(
    workspace_root: &Utf8Path,
    cargo_flags: &[&str],
) -> Result<Utf8PathBuf, String> {
    let status = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--quiet",
            "--package",
            "seampact-cli",
            "--bin",
            "seampact",
        ])
        .args(cargo_flags)
        .current_dir(workspace_root)
        .status()
        .map_err(|error| format!("cannot start cargo: {error}"))?;

    if !status.success() {
        return Err("the release build of seampact-cli failed".to_owned());
    }

    let target = std::env::var("CARGO_TARGET_DIR")
        .map_or_else(|_| workspace_root.join("target"), Utf8PathBuf::from);

    Ok(target.join("release").join("seampact"))
}
