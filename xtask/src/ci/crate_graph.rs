//! The crates of the workspace and which of them depend on which, from `cargo metadata`.

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use anyhow::Context;
use camino::Utf8Path;
use serde_json::Value;

/// The workspace packages, by directory, and their direct dependencies within the workspace.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrateGraph {
    /// Repository-relative directory (`crates/ir`) to package name.
    packages: BTreeMap<String, String>,
    /// Package name to the workspace packages that depend on it, in any dependency kind.
    dependents: BTreeMap<String, BTreeSet<String>>,
}

impl CrateGraph {
    /// Reads the graph of the workspace at `workspace_root`.
    pub fn read(workspace_root: &Utf8Path) -> anyhow::Result<Self> {
        let output = Command::new("cargo")
            .args(["metadata", "--format-version", "1", "--no-deps"])
            .current_dir(workspace_root)
            .output()
            .context("cannot start cargo")?;

        anyhow::ensure!(
            output.status.success(),
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );

        let metadata: Value =
            serde_json::from_slice(&output.stdout).context("cargo metadata printed no JSON")?;

        Self::from_metadata(&metadata)
    }

    fn from_metadata(metadata: &Value) -> anyhow::Result<Self> {
        let root = string_member(metadata, "workspace_root")?;
        let listed = metadata
            .get("packages")
            .and_then(Value::as_array)
            .context("cargo metadata lists no packages")?;
        let mut graph = Self::default();

        for package in listed {
            let name = string_member(package, "name")?;
            let manifest = Utf8Path::new(string_member(package, "manifest_path")?);
            let directory = manifest
                .parent()
                .and_then(|directory| directory.strip_prefix(root).ok())
                .with_context(|| format!("{manifest} is not inside the workspace {root}"))?;

            graph
                .packages
                .insert(directory.as_str().replace('\\', "/"), name.to_owned());

            let dependencies = package
                .get("dependencies")
                .and_then(Value::as_array)
                .with_context(|| format!("cargo metadata lists no dependencies of {name}"))?;

            for dependency in dependencies {
                graph
                    .dependents
                    .entry(string_member(dependency, "name")?.to_owned())
                    .or_default()
                    .insert(name.to_owned());
            }
        }

        Ok(graph)
    }

    /// The package in `directory`, a repository-relative path such as `crates/ir`.
    pub fn package_in(&self, directory: &str) -> Option<&str> {
        self.packages.get(directory).map(String::as_str)
    }

    /// Every package with its directory.
    pub fn packages(&self) -> impl Iterator<Item = (&str, &str)> {
        self.packages
            .iter()
            .map(|(directory, name)| (directory.as_str(), name.as_str()))
    }

    /// `touched` and every workspace package that depends on one of them, directly or not.
    pub fn with_dependents(&self, touched: BTreeSet<String>) -> BTreeSet<String> {
        let mut pending: Vec<String> = touched.iter().cloned().collect();
        let mut reached = touched;

        while let Some(name) = pending.pop() {
            for dependent in self.dependents.get(&name).into_iter().flatten() {
                if reached.insert(dependent.clone()) {
                    pending.push(dependent.clone());
                }
            }
        }

        reached
    }
}

fn string_member<'value>(value: &'value Value, member: &str) -> anyhow::Result<&'value str> {
    value
        .get(member)
        .and_then(Value::as_str)
        .with_context(|| format!("cargo metadata has no string member {member}"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn package(name: &str, dependencies: &[&str]) -> Value {
        let dependencies: Vec<Value> = dependencies
            .iter()
            .map(|dependency| json!({ "name": dependency }))
            .collect();

        json!({
            "name": name,
            "manifest_path": format!("/work/crates/{name}/Cargo.toml"),
            "dependencies": dependencies,
        })
    }

    #[test]
    fn the_dependents_of_a_crate_are_followed_through_other_crates_and_cycles() {
        let graph = CrateGraph::from_metadata(&json!({
            "workspace_root": "/work",
            "packages": [
                package("base", &["top"]),
                package("middle", &["base", "serde"]),
                package("top", &["middle"]),
                package("apart", &[]),
            ],
        }))
        .unwrap();

        let reached = graph.with_dependents(BTreeSet::from(["base".to_owned()]));

        assert_eq!(graph.package_in("crates/base"), Some("base"));
        assert_eq!(
            reached.into_iter().collect::<Vec<_>>(),
            ["base", "middle", "top"]
        );
    }
}
