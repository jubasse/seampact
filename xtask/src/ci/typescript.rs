//! `ci typescript`: the type check of the TypeScript sources, then the vitest tests of the selected
//! directories.

use std::process::{Command, ExitCode};

use anyhow::Context;
use camino::Utf8Path;

use crate::usage_error;

/// Runs `pnpm typecheck`, then vitest on `filters`, the `vitest` output of `ci plan`; no filter runs
/// no test.
pub fn run_typescript(workspace_root: &Utf8Path, filters: &[String]) -> anyhow::Result<ExitCode> {
    // A flag would change what vitest runs, and could make a selection that tests nothing pass.
    if let Some(flag) = filters.iter().find(|filter| filter.starts_with('-')) {
        let problem = format!("`{flag}` is no path filter of ci typescript");

        return Ok(usage_error(Some(&problem)));
    }

    if !pnpm_succeeds(workspace_root, &["typecheck"])? {
        return Ok(ExitCode::FAILURE);
    }

    if filters.is_empty() {
        println!("ci typescript: empty selection, no vitest test to run");

        return Ok(ExitCode::SUCCESS);
    }

    if pnpm_succeeds(workspace_root, &vitest_arguments(filters))? {
        return Ok(ExitCode::SUCCESS);
    }

    Ok(ExitCode::FAILURE)
}

fn vitest_arguments(filters: &[String]) -> Vec<&str> {
    ["vitest", "run"]
        .into_iter()
        .chain(filters.iter().map(String::as_str))
        .collect()
}

fn pnpm_succeeds(workspace_root: &Utf8Path, arguments: &[&str]) -> anyhow::Result<bool> {
    let status = Command::new("pnpm")
        .args(arguments)
        .current_dir(workspace_root)
        .status()
        .context("cannot start pnpm")?;

    Ok(status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vitest_runs_the_selected_directories() {
        let filters = [
            "packages/core/spec".to_owned(),
            "scripts/consumers".to_owned(),
        ];

        assert_eq!(
            vitest_arguments(&filters),
            ["vitest", "run", "packages/core/spec", "scripts/consumers"]
        );
    }
}
