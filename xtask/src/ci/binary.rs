//! `ci binary`: the release binary of the change, written where the app jobs take it.

use std::fs;

use anyhow::Context;
use camino::Utf8Path;

use crate::release_binary::build_release_binary;

/// Builds `seampact` on the committed lock file and copies it to `out`.
pub fn write_binary(workspace_root: &Utf8Path, out: &Utf8Path) -> anyhow::Result<()> {
    let binary = build_release_binary(workspace_root, &["--locked"]).map_err(anyhow::Error::msg)?;
    let missing_directory = out
        .parent()
        .filter(|directory| !directory.as_str().is_empty());

    if let Some(directory) = missing_directory {
        fs::create_dir_all(directory).with_context(|| format!("cannot create {directory}"))?;
    }

    fs::copy(&binary, out).with_context(|| format!("cannot copy {binary} to {out}"))?;

    println!("ci binary: {out}");

    Ok(())
}
