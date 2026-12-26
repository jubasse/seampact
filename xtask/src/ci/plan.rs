//! `ci plan`: the selection of a change, printed and written to `GITHUB_OUTPUT`.

use std::fs::OpenOptions;
use std::io::Write;

use anyhow::Context;
use camino::Utf8Path;

use super::crate_graph::CrateGraph;
use super::outside_reads::OutsideReads;
use super::selection::{CrateSelection, OracleSelection, Repository, Selection};
use super::touched_paths::touched_paths;

/// The variable GitHub Actions names the file of a step's outputs with.
const OUTPUT_FILE_VARIABLE: &str = "GITHUB_OUTPUT";

/// The word of `ci test` and `ci oracle` that selects everything.
pub const WHOLE_WORKSPACE_WORD: &str = "--workspace";
pub const EVERY_CASE_WORD: &str = "--all";

/// How many paths a line of the summary names.
const NAMED_PATHS: usize = 10;

/// What one plan reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanRequest {
    /// The paths changed on `head` since it left `base`.
    Range { base: String, head: String },
    /// No revision to compare with: everything is selected.
    Everything,
}

/// Prints what the change of `request` needs checked, and writes it to `GITHUB_OUTPUT` when set.
pub fn run_plan(workspace_root: &Utf8Path, request: &PlanRequest) -> anyhow::Result<()> {
    let graph = CrateGraph::read(workspace_root)?;
    let reads = OutsideReads::scan(workspace_root, &graph)?;
    let repository = Repository {
        root: workspace_root,
        graph: &graph,
        reads: &reads,
    };
    let selection = match request {
        PlanRequest::Range { base, head } => {
            let touched = touched_paths(workspace_root, base, head)?;

            println!(
                "ci plan: {} paths touched from {base} to {head}",
                touched.len()
            );

            repository.select(&touched)?
        }
        PlanRequest::Everything => {
            println!("ci plan: no revision to compare with, everything is selected");

            repository.everything()?
        }
    };
    let outputs = outputs_of(&selection);

    print_summary(&selection, &outputs);

    write_outputs(&outputs)
}

/// The outputs, by name; an empty value is an empty selection.
fn outputs_of(selection: &Selection) -> [(&'static str, String); 5] {
    let crates = match &selection.crates {
        CrateSelection::Workspace => WHOLE_WORKSPACE_WORD.to_owned(),
        CrateSelection::Packages(packages) => joined(packages.iter().cloned()),
    };
    let apps = json_array(selection.apps.iter().map(|family| family.as_str()));
    let runtimes = json_array(selection.runtimes.iter().map(|runtime| runtime.as_str()));

    [
        ("crates", crates),
        (
            "oracle",
            joined(oracle_words(&selection.oracle).into_iter()),
        ),
        ("apps", apps),
        ("runtimes", runtimes),
        ("vitest", joined(selection.vitest.iter().cloned())),
    ]
}

/// A JSON array of `names`, so a job matrix reads it.
fn json_array<'name>(names: impl Iterator<Item = &'name str>) -> String {
    let quoted: Vec<String> = names.map(|name| format!("\"{name}\"")).collect();

    format!("[{}]", quoted.join(","))
}

/// The arguments of `ci oracle`, one word a run.
fn oracle_words(oracle: &OracleSelection) -> Vec<String> {
    if oracle.everything {
        return vec![EVERY_CASE_WORD.to_owned()];
    }

    let half = oracle.half.map(|half| format!("--half={half}"));
    let tools = oracle.tools.iter().map(|tool| format!("--tool={tool}"));
    let fixtures = oracle
        .fixtures
        .iter()
        .map(|directory| format!("--fixtures={directory}"));

    half.into_iter().chain(tools).chain(fixtures).collect()
}

fn joined(words: impl Iterator<Item = String>) -> String {
    words.collect::<Vec<_>>().join(" ")
}

fn print_summary(selection: &Selection, outputs: &[(&str, String)]) {
    print_paths("are in no row of the table", &selection.unknown_paths);
    print_paths("select the whole workspace", &selection.workspace_paths);

    if !selection.night_targets.is_empty() {
        println!(
            "ci plan: left to the night run: targets {}",
            joined(selection.night_targets.iter().cloned())
        );
    }

    if selection.vitest_of_every_package_left_to_night {
        println!("ci plan: left to the night run: the vitest tests of every package");
    }

    if outputs
        .iter()
        .all(|(_, value)| value.is_empty() || value == "[]")
    {
        println!("ci plan: empty selection, nothing to test, compare or build");
    }

    for (name, value) in outputs {
        println!("{name}={value}");
    }
}

/// Says which paths widened the selection, so no wide run is left unexplained.
fn print_paths(what: &str, paths: &[String]) {
    if paths.is_empty() {
        return;
    }

    let named: Vec<&str> = paths.iter().take(NAMED_PATHS).map(String::as_str).collect();

    println!(
        "ci plan: {} paths {what}, among them {}",
        paths.len(),
        named.join(", ")
    );
}

fn write_outputs(outputs: &[(&str, String)]) -> anyhow::Result<()> {
    let Some(path) = std::env::var_os(OUTPUT_FILE_VARIABLE) else {
        return Ok(());
    };
    let mut file = OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .with_context(|| format!("cannot open {OUTPUT_FILE_VARIABLE} {}", path.display()))?;

    for (name, value) in outputs {
        writeln!(file, "{name}={value}")
            .with_context(|| format!("cannot write {OUTPUT_FILE_VARIABLE} {}", path.display()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn the_oracle_words_are_one_run_each_and_all_alone() {
        let narrow = OracleSelection {
            everything: false,
            half: Some("tree.nodes"),
            tools: BTreeSet::from(["cli"]),
            fixtures: BTreeSet::from(["golden".to_owned()]),
        };
        let all = OracleSelection {
            everything: true,
            ..OracleSelection::default()
        };

        assert_eq!(
            oracle_words(&narrow),
            ["--half=tree.nodes", "--tool=cli", "--fixtures=golden"]
        );
        assert_eq!(oracle_words(&all), ["--all"]);
    }
}
