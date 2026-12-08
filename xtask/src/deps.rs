//! The gate step `deps`: the dependency direction of the generator crates, as allow lists over
//! `cargo tree -e normal` (generators.md section 3, families.md section 4).

use std::collections::BTreeSet;
use std::process::Command;

use camino::Utf8Path;

use crate::outcome::{StepOutcome, StepReport};

/// The name of the step in the gate report.
pub const DEPS_STEP: &str = "deps";

/// The prefix of every workspace crate.
const WORKSPACE_PREFIX: &str = "seampact-";

/// The directory prefix of a family library crate.
const FAMILY_PREFIX: &str = "family-";

/// The directory prefix of a target crate.
const TARGET_PREFIX: &str = "gen-";

/// What a family library or a target crate may reach, with everything those reach.
const GENERATOR_BASE_CRATES: [&str; 7] = [
    "seampact-target",
    "seampact-ir",
    "seampact-json",
    "seampact-js",
    "seampact-naming",
    "seampact-plan",
    "seampact-code-model",
];

/// A family library and the libraries it may reach beyond the base crates.
struct LibraryEdges {
    library: &'static str,
    reaches: &'static [&'static str],
}

/// The fixed library-to-library edges (families.md section 4, code-model.md section 2); a library
/// absent from it, such as `family-php` or `family-python`, reaches only the base crates. Which libraries a target crate reaches is held by review and by cargo's
/// cycle rule, so a new target needs no row.
const LIBRARY_EDGES: [LibraryEdges; 5] = [
    LibraryEdges {
        library: "seampact-family-validators",
        reaches: &["seampact-family-typescript"],
    },
    LibraryEdges {
        library: "seampact-family-fetch-client",
        reaches: &["seampact-family-typescript"],
    },
    LibraryEdges {
        library: "seampact-family-front-queries",
        reaches: &["seampact-family-typescript", "seampact-family-fetch-client"],
    },
    LibraryEdges {
        library: "seampact-family-node-server",
        reaches: &["seampact-family-typescript", "seampact-family-validators"],
    },
    LibraryEdges {
        library: "seampact-family-django",
        reaches: &["seampact-family-python"],
    },
];

/// A target that runs on another target's placement, and so reaches its crate.
struct TargetEdge {
    target: &'static str,
    builds_on: &'static str,
}

/// The targets that build on another target's crate: `api-platform` runs on the Symfony placement.
const TARGET_EDGES: [TargetEdge; 1] = [TargetEdge {
    target: "seampact-gen-api-platform",
    builds_on: "seampact-gen-symfony",
}];

/// Whether `target` may reach the target crate `dependency`.
fn builds_on(target: &str, dependency: &str) -> bool {
    TARGET_EDGES
        .iter()
        .any(|edge| edge.target == target && edge.builds_on == dependency)
}

/// The libraries `library` may reach: its row of [`LIBRARY_EDGES`], with the rows of those.
fn libraries_reachable_from(library: &str) -> BTreeSet<&'static str> {
    let mut reachable = BTreeSet::new();
    let mut pending = vec![library];

    while let Some(current) = pending.pop() {
        let row = LIBRARY_EDGES.iter().find(|edges| edges.library == current);

        for reached in row.map_or(&[][..], |edges| edges.reaches) {
            if reachable.insert(*reached) {
                pending.push(reached);
            }
        }
    }

    reachable
}

/// A crate that must not reach another with its default features, as the release binary builds
/// it, whatever the allow lists say.
struct ForbiddenEdge {
    from: &'static str,
    to: &'static str,
}

const FORBIDDEN_EDGES: [ForbiddenEdge; 11] = [
    ForbiddenEdge {
        from: "seampact-generate",
        to: "seampact-generators",
    },
    ForbiddenEdge {
        from: "seampact-cli-config",
        to: "seampact-compiler",
    },
    ForbiddenEdge {
        from: "seampact-cli",
        to: "seampact-gen-probe",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-access-identity",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-access-rights",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-derive-errors",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-derive-wire",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-link",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-tree-nodes",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-tree-schemas",
    },
    ForbiddenEdge {
        from: "seampact-openapi",
        to: "seampact-pass-tree-shared",
    },
];

/// Runs the step: every problem on its own line, the step failed when there is one.
pub fn deps_gate_step(workspace_root: &Utf8Path) -> StepReport {
    match dependency_problems(workspace_root) {
        Ok(problems) if problems.is_empty() => StepReport {
            outcome: StepOutcome::Passed { step: DEPS_STEP },
            stdout: String::new(),
            stderr: String::new(),
        },
        Ok(problems) => StepReport {
            outcome: StepOutcome::Failed { step: DEPS_STEP },
            stdout: String::new(),
            stderr: problems.join("\n") + "\n",
        },
        Err(problem) => StepReport::failed_with(DEPS_STEP, &problem),
    }
}

fn dependency_problems(workspace_root: &Utf8Path) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    let generator_crates = generator_crates(workspace_root)?;
    let workspace_crates = workspace_crates(workspace_root)?;
    let base_crates: Vec<&str> = GENERATOR_BASE_CRATES
        .into_iter()
        .filter(|name| workspace_crates.contains(*name))
        .collect();
    let base_closure = reached_crates(workspace_root, &base_crates)?;

    let family_crate_prefix = format!("{WORKSPACE_PREFIX}{FAMILY_PREFIX}");

    for crate_name in &generator_crates {
        let reached = reached_crates(workspace_root, &[crate_name.as_str()])?;
        let is_library = crate_name.starts_with(&family_crate_prefix);
        let reachable_libraries = libraries_reachable_from(crate_name);

        for dependency in reached
            .iter()
            .filter(|dependency| *dependency != crate_name)
        {
            // A target may sit on any library and on the target it builds on; a library on the
            // libraries of its row only.
            let is_allowed_library = if is_library {
                reachable_libraries.contains(dependency.as_str())
            } else {
                dependency.starts_with(&family_crate_prefix) || builds_on(crate_name, dependency)
            };
            let is_allowed = base_closure.contains(dependency) || is_allowed_library;

            if !is_allowed {
                problems.push(format!(
                    "{crate_name} reaches {dependency}, which its allow list does not name"
                ));
            }
        }
    }

    for edge in &FORBIDDEN_EDGES {
        let reached = reached_crates(workspace_root, &[edge.from])?;

        if reached.contains(edge.to) {
            problems.push(format!("{} reaches {}", edge.from, edge.to));
        }
    }

    Ok(problems)
}

/// The packages of the `family-*` and `gen-*` directories of `crates/`.
fn generator_crates(workspace_root: &Utf8Path) -> Result<Vec<String>, String> {
    let crates_directory = workspace_root.join("crates");
    let entries = crates_directory
        .read_dir_utf8()
        .map_err(|error| format!("{DEPS_STEP}: cannot list {crates_directory}: {error}"))?;
    let mut names = Vec::new();

    for entry in entries {
        let entry = entry
            .map_err(|error| format!("{DEPS_STEP}: cannot list {crates_directory}: {error}"))?;
        let directory = entry.file_name();

        if directory.starts_with(FAMILY_PREFIX) || directory.starts_with(TARGET_PREFIX) {
            names.push(format!("{WORKSPACE_PREFIX}{directory}"));
        }
    }

    names.sort();

    Ok(names)
}

/// The workspace crates, so a base crate not built yet (`seampact-plan`) is left out.
fn workspace_crates(workspace_root: &Utf8Path) -> Result<BTreeSet<String>, String> {
    let crates_directory = workspace_root.join("crates");
    let entries = crates_directory
        .read_dir_utf8()
        .map_err(|error| format!("{DEPS_STEP}: cannot list {crates_directory}: {error}"))?;

    entries
        .map(|entry| {
            entry
                .map(|entry| format!("{WORKSPACE_PREFIX}{}", entry.file_name()))
                .map_err(|error| format!("{DEPS_STEP}: cannot list {crates_directory}: {error}"))
        })
        .collect()
}

/// The workspace crates `packages` reach through normal dependencies, the packages included.
fn reached_crates(
    workspace_root: &Utf8Path,
    packages: &[&str],
) -> Result<BTreeSet<String>, String> {
    let mut command = Command::new("cargo");

    command
        .args([
            "tree", "--edges", "normal", "--prefix", "none", "--format", "{p}",
        ])
        .current_dir(workspace_root);

    for package in packages {
        command.args(["--package", package]);
    }

    let output = command
        .output()
        .map_err(|error| format!("{DEPS_STEP}: cannot start cargo tree: {error}"))?;

    if !output.status.success() {
        return Err(format!(
            "{DEPS_STEP}: cargo tree of {} failed: {}",
            packages.join(", "),
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| name.starts_with(WORKSPACE_PREFIX))
        .map(str::to_owned)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_reaches_its_row_and_the_rows_of_its_libraries() {
        let reachable = |library: &str| -> Vec<&str> {
            libraries_reachable_from(library).into_iter().collect()
        };

        assert_eq!(
            reachable("seampact-family-front-queries"),
            ["seampact-family-fetch-client", "seampact-family-typescript"]
        );
        assert_eq!(
            reachable("seampact-family-node-server"),
            ["seampact-family-typescript", "seampact-family-validators"]
        );
        assert_eq!(
            reachable("seampact-family-django"),
            ["seampact-family-python"]
        );
        assert_eq!(reachable("seampact-family-php"), Vec::<&str>::new());
        assert_eq!(reachable("seampact-family-typescript"), Vec::<&str>::new());
    }

    #[test]
    fn only_api_platform_builds_on_another_target() {
        assert!(builds_on(
            "seampact-gen-api-platform",
            "seampact-gen-symfony"
        ));
        assert!(!builds_on("seampact-gen-laravel", "seampact-gen-symfony"));
        assert!(!builds_on(
            "seampact-gen-api-platform",
            "seampact-gen-laravel"
        ));
    }
}
