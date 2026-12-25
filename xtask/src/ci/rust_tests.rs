//! `ci test`: the test step of the gate on the selected crates, its output streamed.

use std::process::{Command, ExitCode};

use anyhow::Context;
use camino::Utf8Path;

use super::crate_graph::CrateGraph;
use super::plan::WHOLE_WORKSPACE_WORD;
use crate::gate_steps::NEXTEST_STEP;
use crate::usage_error;

/// What CI asks of nextest beyond the gate: the committed lock file, a selection that holds tests,
/// and every failure in one run.
const CI_FLAGS: [&str; 3] = ["--locked", "--no-tests=fail", "--no-fail-fast"];

/// Runs the tests of `words`: [`WHOLE_WORKSPACE_WORD`], or crate names; none is an empty selection.
pub fn run_tests(workspace_root: &Utf8Path, words: &[String]) -> anyhow::Result<ExitCode> {
    if words.is_empty() {
        println!("ci test: empty selection, no test to run");

        return Ok(ExitCode::SUCCESS);
    }

    let graph = CrateGraph::read(workspace_root)?;
    let arguments = match nextest_arguments(&graph, words) {
        Ok(arguments) => arguments,
        Err(problem) => return Ok(usage_error(Some(&problem))),
    };
    let status = Command::new("cargo")
        .args(&arguments)
        .current_dir(workspace_root)
        .status()
        .context("cannot start cargo nextest")?;

    if status.success() {
        return Ok(ExitCode::SUCCESS);
    }

    Ok(ExitCode::FAILURE)
}

/// The arguments of the gate's test step, its workspace scope replaced by the one of `words`.
fn nextest_arguments(graph: &CrateGraph, words: &[String]) -> Result<Vec<String>, String> {
    let scope = if words == [WHOLE_WORKSPACE_WORD] {
        words.to_vec()
    } else {
        let is_a_crate = |word: &String| graph.packages().any(|(_, package)| package == word);

        if let Some(unknown) = words.iter().find(|word| !is_a_crate(word)) {
            return Err(format!(
                "`{unknown}` is no crate of the workspace: name crates, or {WHOLE_WORKSPACE_WORD} alone"
            ));
        }

        words
            .iter()
            .flat_map(|word| ["--package".to_owned(), word.clone()])
            .collect()
    };
    let gate_arguments = NEXTEST_STEP
        .arguments
        .iter()
        .filter(|argument| **argument != WHOLE_WORKSPACE_WORD)
        .map(|argument| (*argument).to_owned());

    Ok(gate_arguments
        .chain(scope)
        .chain(CI_FLAGS.map(str::to_owned))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments_of(words: &str) -> Result<String, String> {
        let graph = CrateGraph::read(&crate::workspace_root().unwrap()).unwrap();
        let words: Vec<String> = words.split_whitespace().map(str::to_owned).collect();

        nextest_arguments(&graph, &words).map(|arguments| arguments.join(" "))
    }

    #[test]
    fn the_gate_test_step_takes_the_selected_scope() {
        assert_eq!(
            arguments_of("--workspace").unwrap(),
            "nextest run --run-ignored all --workspace --locked --no-tests=fail --no-fail-fast"
        );
        assert_eq!(
            arguments_of("seampact-cli xtask").unwrap(),
            "nextest run --run-ignored all --package seampact-cli --package xtask --locked --no-tests=fail --no-fail-fast"
        );
    }

    #[test]
    fn an_unknown_crate_is_refused() {
        for refused in ["seampact-cli nothing", "--workspace seampact-cli"] {
            assert!(arguments_of(refused).is_err(), "{refused}");
        }
    }
}
