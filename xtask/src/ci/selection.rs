//! What a set of touched paths selects, read from the table, the crate graph and the repository.

use std::collections::BTreeSet;

use anyhow::Context;
use camino::Utf8Path;

use super::crate_graph::CrateGraph;
use super::outside_reads::OutsideReads;
use super::selection_table::{
    self, CONSUMER_TARGETS, EVERYTHING, Family, OracleScope, PASS_HALVES, Row, Runtime, TestScope,
    VitestScope,
};

/// The files that make a directory of `fixtures/` hold oracle fixtures or tool cases.
const CASE_FILES: [&str; 6] = [
    "workspace.yaml",
    "api.yaml",
    "cli.json",
    "diff.options.json",
    "merge.json",
    "bundle.json",
];

/// The directory of `fixtures/` that holds the expected outputs of the others.
const EXPECTED_OUTPUTS: &str = "expected";

/// The crates that hold tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrateSelection {
    /// The whole workspace.
    Workspace,
    /// These packages; empty when no Rust test is needed.
    Packages(BTreeSet<String>),
}

/// The oracle runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OracleSelection {
    /// Every fixture and tool case; the other members are then empty.
    pub everything: bool,
    /// One half alone.
    pub half: Option<&'static str>,
    /// Tools run alone.
    pub tools: BTreeSet<&'static str>,
    /// Directories of `fixtures/` run alone.
    pub fixtures: BTreeSet<String>,
}

/// What a change needs checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub crates: CrateSelection,
    pub oracle: OracleSelection,
    pub apps: BTreeSet<Family>,
    /// Path filters of vitest.
    pub vitest: BTreeSet<String>,
    /// The touched paths that no row matches, each of which selected everything.
    pub unknown_paths: Vec<String>,
    /// The touched paths that selected the whole workspace.
    pub workspace_paths: Vec<String>,
    /// The touched sample app targets no app of the fast tier builds.
    pub night_targets: BTreeSet<String>,
    /// Whether a path asked for every vitest test, which only the night run has the time for.
    pub vitest_of_every_package_left_to_night: bool,
    pub runtimes: BTreeSet<Runtime>,
}

/// What the selection reads beside the table.
#[derive(Debug)]
pub struct Repository<'run> {
    pub root: &'run Utf8Path,
    pub graph: &'run CrateGraph,
    pub reads: &'run OutsideReads,
}

/// The selection being built, before the dependents and the lone pass half are settled.
#[derive(Debug, Default)]
struct Gathered {
    touched_packages: BTreeSet<String>,
    /// The sources of a full oracle run: a pass crate with a half, or `None` for anything else.
    oracle_sources: BTreeSet<Option<&'static str>>,
    tools: BTreeSet<&'static str>,
    fixtures: BTreeSet<String>,
    apps: BTreeSet<Family>,
    vitest: BTreeSet<String>,
    unknown_paths: Vec<String>,
    workspace_paths: Vec<String>,
    night_targets: BTreeSet<String>,
    vitest_of_every_package_left_to_night: bool,
    runtimes: BTreeSet<Runtime>,
}

impl Repository<'_> {
    /// What `touched_paths` select.
    pub fn select(&self, touched_paths: &[String]) -> anyhow::Result<Selection> {
        let mut gathered = Gathered::default();

        for path in touched_paths {
            let row = self.row_of(path).unwrap_or_else(|| {
                gathered.unknown_paths.push(path.clone());

                &EVERYTHING
            });

            self.gather(path, row, &mut gathered)?;
        }

        Ok(self.settled(gathered))
    }

    /// What a path no row matches selects, for a run with no revision to compare with.
    pub fn everything(&self) -> anyhow::Result<Selection> {
        let mut gathered = Gathered::default();

        self.gather("", &EVERYTHING, &mut gathered)?;

        let mut selection = self.settled(gathered);

        // No path was touched, so none is named.
        selection.workspace_paths.clear();

        Ok(selection)
    }

    /// The row of `path`; `None` also for a crate the graph no longer has, as its dependents are
    /// unknown.
    fn row_of(&self, path: &str) -> Option<&'static Row> {
        let row = selection_table::row_of(path)?;

        if row.tests == TestScope::Crate && self.package_of(path).is_none() {
            return None;
        }

        Some(row)
    }

    fn package_of(&self, path: &str) -> Option<&str> {
        leading_segments(path, 2).and_then(|directory| self.graph.package_in(directory))
    }

    fn gather(&self, path: &str, row: &Row, gathered: &mut Gathered) -> anyhow::Result<()> {
        match row.tests {
            TestScope::Nothing => {}
            TestScope::Crate => {
                gathered
                    .touched_packages
                    .extend(self.package_of(path).map(str::to_owned));
            }
            TestScope::Workspace => gathered.workspace_paths.push(path.to_owned()),
        }

        gathered
            .touched_packages
            .extend(self.reads.readers_of(path).map(str::to_owned));

        match row.oracle {
            OracleScope::Nothing => {}
            OracleScope::Everything => {
                gathered.oracle_sources.insert(half_of(path));
            }
            OracleScope::Tools(tools) => gathered.tools.extend(tools),
            OracleScope::FixtureDirectory => self.gather_fixtures(path, gathered)?,
        }

        gathered.apps.extend(row.apps);
        gathered.runtimes.extend(row.runtimes);

        if row.apps.is_empty() {
            gathered
                .night_targets
                .extend(consumer_target_of(path).map(str::to_owned));
        }

        match row.vitest {
            VitestScope::Nothing => {}
            VitestScope::Package => gathered.vitest.extend(self.tested_package(path)?),
            VitestScope::Directory(directory) => {
                gathered.vitest.insert(directory.to_owned());
            }
            VitestScope::NightRun => gathered.vitest_of_every_package_left_to_night = true,
        }

        Ok(())
    }

    fn gather_fixtures(&self, path: &str, gathered: &mut Gathered) -> anyhow::Result<()> {
        let directory = path
            .split_once('/')
            .and_then(|(_, below)| below.split_once('/'))
            .map(|(directory, _)| directory)
            .filter(|directory| *directory != EXPECTED_OUTPUTS);
        let location = directory.map(|directory| self.root.join("fixtures").join(directory));

        match (directory, location) {
            (Some(directory), Some(location)) if location.is_dir() => {
                if holds_a_file(&location, &|name| CASE_FILES.contains(&name))? {
                    gathered.fixtures.insert(directory.to_owned());
                }
            }
            // An expected output, a shared file or a removed directory: no narrower run covers it.
            _ => {
                gathered.oracle_sources.insert(None);
            }
        }

        Ok(())
    }

    /// The package directory of `path` when it has vitest tests: vitest fails on a filter that
    /// matches no test.
    fn tested_package(&self, path: &str) -> anyhow::Result<Option<String>> {
        let Some(directory) = leading_segments(path, 3) else {
            return Ok(None);
        };
        let location = self.root.join(directory);

        if !location.is_dir() || !holds_a_file(&location, &|name| name.ends_with(".test.ts"))? {
            return Ok(None);
        }

        Ok(Some(directory.to_owned()))
    }

    fn settled(&self, gathered: Gathered) -> Selection {
        let crates = if gathered.workspace_paths.is_empty() {
            CrateSelection::Packages(self.graph.with_dependents(gathered.touched_packages))
        } else {
            CrateSelection::Workspace
        };
        let lone_half = match gathered.oracle_sources.iter().collect::<Vec<_>>()[..] {
            [source] => *source,
            _ => None,
        };
        let oracle = if lone_half.is_none() && !gathered.oracle_sources.is_empty() {
            OracleSelection {
                everything: true,
                ..OracleSelection::default()
            }
        } else {
            OracleSelection {
                everything: false,
                half: lone_half,
                tools: gathered.tools,
                fixtures: gathered.fixtures,
            }
        };

        Selection {
            crates,
            oracle,
            apps: gathered.apps,
            vitest: gathered.vitest,
            unknown_paths: gathered.unknown_paths,
            workspace_paths: gathered.workspace_paths,
            night_targets: gathered.night_targets,
            vitest_of_every_package_left_to_night: gathered.vitest_of_every_package_left_to_night,
            runtimes: gathered.runtimes,
        }
    }
}

fn half_of(path: &str) -> Option<&'static str> {
    let directory = leading_segments(path, 2)?;

    PASS_HALVES
        .iter()
        .find(|(pass, _)| *pass == directory)
        .map(|(_, half)| *half)
}

/// The sample app target holding `path`.
fn consumer_target_of(path: &str) -> Option<&str> {
    let below = path.strip_prefix(CONSUMER_TARGETS)?;

    below.split_once('/').map(|(target, _)| target)
}

/// The first `count` segments of `path`, when it has something below them.
fn leading_segments(path: &str, count: usize) -> Option<&str> {
    let (end, _) = path.match_indices('/').nth(count.checked_sub(1)?)?;

    path.get(..end)
}

/// Whether a file below `directory`, `node_modules` left out, has a name `wanted` accepts.
fn holds_a_file(directory: &Utf8Path, wanted: &dyn Fn(&str) -> bool) -> anyhow::Result<bool> {
    let mut pending = vec![directory.to_owned()];

    while let Some(directory) = pending.pop() {
        let entries = directory
            .read_dir_utf8()
            .with_context(|| format!("cannot list {directory}"))?;

        for entry in entries {
            let entry = entry.with_context(|| format!("cannot list {directory}"))?;

            if entry.path().is_dir() {
                if entry.file_name() != "node_modules" {
                    pending.push(entry.path().to_owned());
                }
            } else if wanted(entry.file_name()) {
                return Ok(true);
            }
        }
    }

    Ok(false)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn workspace_root() -> camino::Utf8PathBuf {
        crate::workspace_root().unwrap()
    }

    fn selected(paths: &[&str]) -> Selection {
        let root = workspace_root();
        let graph = CrateGraph::read(&root).unwrap();
        let reads = OutsideReads::scan(&root, &graph).unwrap();
        let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();

        Repository {
            root: &root,
            graph: &graph,
            reads: &reads,
        }
        .select(&paths)
        .unwrap()
    }

    fn packages(selection: &Selection) -> &BTreeSet<String> {
        match &selection.crates {
            CrateSelection::Packages(packages) => packages,
            CrateSelection::Workspace => panic!("the whole workspace was selected"),
        }
    }

    #[test]
    fn every_crate_of_the_workspace_matches_a_row() {
        let graph = CrateGraph::read(&workspace_root()).unwrap();

        for (directory, _) in graph.packages() {
            let probe = format!("{directory}/src/lib.rs");

            assert!(selection_table::row_of(&probe).is_some(), "{directory}");
        }
    }

    #[test]
    fn every_top_directory_of_the_repository_matches_a_row() {
        let listing = Command::new("git")
            .args(["ls-files"])
            .current_dir(workspace_root())
            .output()
            .unwrap();
        let listing = String::from_utf8(listing.stdout).unwrap();
        let top_directories: BTreeSet<&str> = listing
            .lines()
            .filter_map(|path| path.split_once('/'))
            .map(|(top, _)| top)
            .collect();

        assert!(top_directories.contains("crates"), "git listed no file");

        for top in top_directories {
            // A crate is matched by its own row, checked above.
            if top == "crates" {
                continue;
            }

            let probe = format!("{top}/probe.unknown");

            assert!(selection_table::row_of(&probe).is_some(), "{top}");
        }
    }

    #[test]
    fn a_path_no_row_matches_selects_everything_and_is_named() {
        for unknown in ["new-directory/file", "crates/removed-crate/src/lib.rs"] {
            let selection = selected(&[unknown]);

            assert_eq!(selection.crates, CrateSelection::Workspace, "{unknown}");
            assert!(selection.oracle.everything, "{unknown}");
            assert_eq!(selection.apps.len(), 5, "{unknown}");
            assert_eq!(selection.unknown_paths, [unknown]);
            assert_eq!(selection.workspace_paths, [unknown]);
        }
    }

    #[test]
    fn a_run_with_no_base_selects_what_an_unknown_path_does() {
        let root = workspace_root();
        let graph = CrateGraph::read(&root).unwrap();
        let reads = OutsideReads::scan(&root, &graph).unwrap();
        let everything = Repository {
            root: &root,
            graph: &graph,
            reads: &reads,
        }
        .everything()
        .unwrap();
        let unknown = selected(&["new-directory/file"]);

        assert_eq!(
            everything,
            Selection {
                unknown_paths: Vec::new(),
                workspace_paths: Vec::new(),
                ..unknown
            }
        );
    }

    #[test]
    fn documentation_and_the_agent_map_select_nothing() {
        let selection = selected(&[
            ".codebase-map/map",
            ".changeset/a.md",
            "docs/backend/new.md",
        ]);

        assert!(packages(&selection).is_empty(), "{selection:?}");
        assert_eq!(selection.oracle, OracleSelection::default());
        assert!(selection.apps.is_empty() && selection.vitest.is_empty());
    }

    #[test]
    fn a_crate_is_tested_with_its_dependents() {
        let selection = selected(&["crates/family-php/src/lib.rs"]);
        let packages = packages(&selection);

        assert!(packages.contains("seampact-gen-laravel"), "{packages:?}");
        assert!(!packages.contains("seampact-compiler"), "{packages:?}");
        assert_eq!(selection.oracle.tools, BTreeSet::from(["cli"]));
        assert_eq!(selection.apps, BTreeSet::from([Family::Laravel]));
    }

    #[test]
    fn a_path_outside_a_crate_selects_the_crates_that_name_it() {
        for (path, reader) in [
            (
                "docs/ir/09-canonical-ids-and-ordering.md",
                "seampact-finalize",
            ),
            ("fixtures/validate/any/api.yaml", "seampact-validate"),
            (
                "packages/core/spec/schemas/ir/examples/minimal.ir.json",
                "seampact-ir",
            ),
        ] {
            let selection = selected(&[path]);

            assert!(packages(&selection).contains(reader), "{path}");
        }
    }

    #[test]
    fn fixtures_run_the_oracle_on_their_directory_when_it_holds_cases() {
        let golden = selected(&["fixtures/golden/reference/api.yaml"]);
        let without_cases = selected(&["fixtures/vectors/removed.json"]);

        assert_eq!(
            golden.oracle.fixtures,
            BTreeSet::from(["golden".to_owned()])
        );
        assert_eq!(without_cases.oracle, OracleSelection::default());

        for no_narrower_run in [
            "fixtures/expected/reference/ir/tasks.json",
            "fixtures/removed-directory/api.yaml",
        ] {
            assert!(
                selected(&[no_narrower_run]).oracle.everything,
                "{no_narrower_run}"
            );
        }
    }

    #[test]
    fn a_lone_pass_runs_its_half_and_anything_more_runs_every_fixture() {
        let lone = selected(&["crates/pass-tree-nodes/src/lib.rs"]);
        let two = selected(&[
            "crates/pass-tree-nodes/src/lib.rs",
            "crates/pass-tree-schemas/src/lib.rs",
        ]);

        assert_eq!(lone.oracle.half, Some("tree.nodes"));
        assert!(!lone.oracle.everything);
        assert!(two.oracle.everything && two.oracle.half.is_none());
    }

    #[test]
    fn a_shared_vector_selects_the_runtimes_that_read_it() {
        let selection = selected(&["fixtures/vectors/digests.json"]);

        assert_eq!(
            selection.runtimes,
            BTreeSet::from([Runtime::Rust, Runtime::Go])
        );
        assert!(selection.apps.is_empty());
    }

    #[test]
    fn a_runtime_selects_itself_alone() {
        for (path, runtime) in [
            ("rust/README.md", Runtime::Rust),
            ("rust/runtime/src/lib.rs", Runtime::Rust),
            ("go/runtime/go.mod", Runtime::Go),
        ] {
            let selection = selected(&[path]);

            assert_eq!(selection.runtimes, BTreeSet::from([runtime]), "{path}");
            assert!(packages(&selection).is_empty(), "{path}");
            assert_eq!(selection.oracle, OracleSelection::default(), "{path}");
            assert!(
                selection.apps.is_empty() && selection.vitest.is_empty(),
                "{path}"
            );
        }
    }

    #[test]
    fn the_go_generator_and_the_packages_it_writes_are_checked_on_both_sides() {
        for path in [
            "crates/family-go/src/go_writer.rs",
            "go/familytest/generated/forms/forms.go",
        ] {
            let selection = selected(&[path]);

            assert_eq!(selection.runtimes, BTreeSet::from([Runtime::Go]), "{path}");
            assert!(
                packages(&selection).contains("seampact-family-go"),
                "{path}"
            );
        }
    }

    #[test]
    fn a_consumer_target_selects_the_app_that_runs_it_or_is_left_to_the_night_run() {
        for (path, apps) in [
            ("targets/laravel/assemble.sh", vec![Family::Laravel]),
            ("php/bundle.sh", vec![Family::Laravel]),
            ("python/boot.py", vec![Family::Fastapi]),
            ("targets/front/tsconfig.json", vec![Family::React]),
            (
                "targets/hono/test/server.mts",
                vec![Family::Node, Family::React],
            ),
            ("targets/symfony/composer.json", vec![]),
        ] {
            let selection = selected(&[&format!("scripts/consumers/{path}")]);
            let night_targets = if apps.is_empty() {
                BTreeSet::from(["symfony".to_owned()])
            } else {
                BTreeSet::new()
            };

            assert_eq!(selection.apps, BTreeSet::from_iter(apps), "{path}");
            assert_eq!(selection.night_targets, night_targets, "{path}");
            assert!(!selection.oracle.everything, "{path}");
            assert!(selection.vitest.contains("scripts/consumers"), "{path}");
        }

        assert_eq!(selected(&["scripts/consumers/cli.ts"]).apps.len(), 5);
    }

    #[test]
    fn every_overlay_of_an_app_target_selects_that_app() {
        let targets = workspace_root().join("scripts/consumers/targets");

        for (app_target, family) in [
            ("hono", Family::Node),
            ("react-tanstack", Family::React),
            ("laravel", Family::Laravel),
            ("fastapi", Family::Fastapi),
            ("spring-boot", Family::Spring),
        ] {
            let mut pending = vec![app_target.to_owned()];

            while let Some(overlay) = pending.pop() {
                let selection = selected(&[&format!("scripts/consumers/targets/{overlay}/a.ts")]);

                assert!(selection.apps.contains(&family), "{app_target}: {overlay}");

                match std::fs::read_to_string(targets.join(&overlay).join("overlay.base")) {
                    Ok(bases) => pending.extend(bases.split_whitespace().map(str::to_owned)),
                    Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::NotFound),
                }
            }
        }
    }

    #[test]
    fn every_pass_half_names_a_crate() {
        let graph = CrateGraph::read(&workspace_root()).unwrap();

        for (pass, half) in PASS_HALVES {
            assert!(graph.package_in(pass).is_some(), "{half}");
        }
    }
}
