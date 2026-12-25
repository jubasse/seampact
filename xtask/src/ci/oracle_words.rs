//! `ci oracle`: one oracle run per word of the `oracle` output of `ci plan`.

use std::process::ExitCode;

use camino::Utf8Path;

use super::plan::EVERY_CASE_WORD;
use crate::usage_error;

/// Runs the oracle once per word; no word is an empty selection.
pub fn run_oracle_words(workspace_root: &Utf8Path, words: &[String]) -> anyhow::Result<ExitCode> {
    if words.is_empty() {
        println!("ci oracle: empty selection, nothing to compare");

        return Ok(ExitCode::SUCCESS);
    }

    let runs: Result<Vec<Vec<String>>, &String> = words
        .iter()
        .map(|word| oracle_arguments(word).ok_or(word))
        .collect();

    match runs {
        Ok(runs) => run_oracle(workspace_root, &runs),
        Err(unknown) => {
            let problem = format!("`{unknown}` is no word of ci oracle");

            Ok(usage_error(Some(&problem)))
        }
    }
}

/// The arguments of `cargo xtask oracle` for one word.
fn oracle_arguments(word: &str) -> Option<Vec<String>> {
    if word == EVERY_CASE_WORD {
        return Some(Vec::new());
    }

    let (flag, value) = word.split_once('=')?;

    if value.is_empty() || value.starts_with("--") {
        return None;
    }

    match flag {
        "--half" | "--tool" => Some(vec![flag.to_owned(), value.to_owned()]),
        // A glob selects what lies below a directory it matches.
        "--fixtures" => Some(vec![value.to_owned()]),
        _ => None,
    }
}

#[cfg(feature = "compiler")]
fn run_oracle(workspace_root: &Utf8Path, runs: &[Vec<String>]) -> anyhow::Result<ExitCode> {
    crate::compiler_tasks::run_oracle_runs(workspace_root, runs)
}

#[cfg(not(feature = "compiler"))]
fn run_oracle(_workspace_root: &Utf8Path, _runs: &[Vec<String>]) -> anyhow::Result<ExitCode> {
    anyhow::bail!("ci oracle links the compiler: run cargo xtask ci oracle, not cargo xtask-light")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_of_the_plan_is_one_oracle_command_line() {
        for (word, arguments) in [
            ("--all", vec![]),
            ("--half=tree.nodes", vec!["--half", "tree.nodes"]),
            ("--tool=cli", vec!["--tool", "cli"]),
            ("--fixtures=golden", vec!["golden"]),
        ] {
            let parsed = oracle_arguments(word);

            assert_eq!(
                parsed,
                Some(arguments.into_iter().map(str::to_owned).collect()),
                "{word}"
            );
        }

        for refused in [
            "golden",
            "--all=x",
            "--fixtures=",
            "--time-limit=3",
            "--tool=--all",
        ] {
            assert_eq!(oracle_arguments(refused), None, "{refused}");
        }
    }
}
