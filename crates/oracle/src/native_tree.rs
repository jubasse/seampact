//! The recorded trees of the native cases: what a 1.x native runtime wrote, which is the
//! TypeScript side of a `native-*` case.

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use serde_json::Value;

use crate::expected::files_below;
use crate::fixtures::{FIXTURES_DIRECTORY, read_text};
use crate::tool_compare::sha256_hex;
use crate::yaml_to_json;
use crate::{ExpectedWrittenFile, OracleError};

/// The directory below the repository root that holds one directory per native target id, and
/// below it one tree per case variant.
const NATIVE_TREE_DIRECTORY: &str = "fixtures/expected/native";

/// The name prefix of a native case directory.
const NATIVE_CASE_PREFIX: &str = "native-";

/// The config of a native case, under its directory: its targets name the trees.
const NATIVE_CASE_CONFIG: &str = "tree/seampact.config.yaml";

/// The files the 1.x runtime wrote for the native case at `case_path`
/// (`.../native-<id>-<variant>`), by path relative to the project root, with their hash and text.
///
/// # Errors
///
/// [`OracleError::Shape`] when no tree is recorded for the case, [`OracleError::Read`] when one
/// cannot be read.
pub(crate) fn read_native_tree(
    repository_root: &Utf8Path,
    case_path: &str,
) -> Result<IndexMap<String, ExpectedWrittenFile>, OracleError> {
    let tree_directory = native_tree_directory(repository_root, case_path)?;

    if !tree_directory.is_dir() {
        return Err(OracleError::Shape {
            path: tree_directory,
            problem: format!(
                "no tree is recorded for {case_path}: record it with `cargo xtask oracle --bless`"
            ),
        });
    }

    let mut tree = IndexMap::new();

    for relative in native_tree_paths(&tree_directory)? {
        let bytes =
            std::fs::read(tree_directory.join(&relative)).map_err(|source| OracleError::Read {
                path: tree_directory.join(&relative),
                source,
            })?;

        tree.insert(
            relative,
            ExpectedWrittenFile {
                sha256: sha256_hex(&bytes),
                text: String::from_utf8(bytes).ok(),
                ustar: None,
            },
        );
    }

    Ok(tree)
}

/// The files of the tree in `tree_directory`, by path relative to it, in order; none when the
/// directory is not there yet.
///
/// # Errors
///
/// [`OracleError::Read`] when the directory cannot be listed.
pub(crate) fn native_tree_paths(tree_directory: &Utf8Path) -> Result<Vec<String>, OracleError> {
    let mut names = Vec::new();

    files_below(tree_directory, "", &mut names)?;
    names.sort();

    Ok(names
        .iter()
        .map(|name| name.trim_start_matches('/').to_owned())
        .collect())
}

/// `fixtures/expected/native/<id>/<variant>` of the case: the id is the target of the case's
/// config that the case name continues, the variant the rest. Neither directory has to exist yet.
///
/// # Errors
///
/// [`OracleError::Shape`] when the case's config names no target that starts the case name,
/// [`OracleError::Read`] when the config cannot be read.
pub(crate) fn native_tree_directory(
    repository_root: &Utf8Path,
    case_path: &str,
) -> Result<Utf8PathBuf, OracleError> {
    let config_path = repository_root
        .join(FIXTURES_DIRECTORY)
        .join(case_path)
        .join(NATIVE_CASE_CONFIG);
    let shape = |problem: String| OracleError::Shape {
        path: config_path.clone(),
        problem,
    };
    let case_name = case_path.rsplit('/').next().unwrap_or(case_path);
    let after_prefix = case_name
        .strip_prefix(NATIVE_CASE_PREFIX)
        .ok_or_else(|| shape(format!("{case_name} is no native case name")))?;

    let text = read_text(&config_path)?;
    let config = yaml_to_json(&text).map_err(shape)?;
    let mut target_ids: Vec<&str> = config
        .get("targets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|target| target.get("use").and_then(Value::as_str))
        .collect();

    target_ids.sort_by_key(|id| std::cmp::Reverse(id.len()));

    let (id, variant) = target_ids
        .iter()
        .find_map(|id| {
            let variant = after_prefix.strip_prefix(id)?.strip_prefix('-')?;

            Some((id, variant))
        })
        .ok_or_else(|| {
            shape(format!(
                "no target used here starts {case_name}: name the case \
                 {NATIVE_CASE_PREFIX}<use>-<variant>"
            ))
        })?;

    Ok(repository_root
        .join(NATIVE_TREE_DIRECTORY)
        .join(id)
        .join(variant))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded_repository() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
        let temporary = tempfile::tempdir()?;
        let native = temporary.path().join(NATIVE_TREE_DIRECTORY);

        std::fs::create_dir_all(native.join("api-platform/tasks/app"))?;
        std::fs::create_dir_all(native.join("laravel/tasks/app"))?;
        std::fs::write(native.join("api-platform/tasks/app/A.php"), "<?php\n")?;
        std::fs::write(
            native.join("laravel/tasks/app/B.php"),
            "<?php\nfinal class B {}\n",
        )?;

        for (case, target) in [
            ("native-api-platform-tasks", "api-platform"),
            ("native-laravel-tasks", "laravel"),
            ("native-laravel-routes-file", "laravel"),
            ("native-go-gin-tasks", "go-gin"),
        ] {
            let tree = temporary
                .path()
                .join(FIXTURES_DIRECTORY)
                .join("cli")
                .join(case)
                .join("tree");

            std::fs::create_dir_all(&tree)?;
            std::fs::write(
                tree.join("seampact.config.yaml"),
                format!("targets:\n  - {{ id: api, use: {target} }}\n"),
            )?;
        }

        Ok(temporary)
    }

    #[test]
    fn a_native_case_reads_the_tree_of_its_target_and_variant()
    -> Result<(), Box<dyn std::error::Error>> {
        let temporary = recorded_repository()?;
        let root =
            Utf8Path::from_path(temporary.path()).ok_or("the temporary directory is not UTF-8")?;

        let tree = read_native_tree(root, "cli/native-laravel-tasks")?;

        assert_eq!(tree.keys().collect::<Vec<_>>(), ["app/B.php"]);
        assert_eq!(
            tree.get("app/B.php").and_then(|file| file.text.as_deref()),
            Some("<?php\nfinal class B {}\n")
        );

        Ok(())
    }

    #[test]
    fn a_target_id_with_a_hyphen_is_found_whole() -> Result<(), Box<dyn std::error::Error>> {
        let temporary = recorded_repository()?;
        let root =
            Utf8Path::from_path(temporary.path()).ok_or("the temporary directory is not UTF-8")?;

        let tree = read_native_tree(root, "cli/native-api-platform-tasks")?;

        assert_eq!(tree.keys().collect::<Vec<_>>(), ["app/A.php"]);

        Ok(())
    }

    #[test]
    fn a_variant_with_no_recorded_tree_is_refused_by_name() -> Result<(), Box<dyn std::error::Error>>
    {
        let temporary = recorded_repository()?;
        let root =
            Utf8Path::from_path(temporary.path()).ok_or("the temporary directory is not UTF-8")?;

        let Err(error) = read_native_tree(root, "cli/native-laravel-routes-file") else {
            return Err("a missing tree is refused".into());
        };

        assert!(error.to_string().contains("native-laravel-routes-file"));

        Ok(())
    }

    #[test]
    fn a_target_with_no_tree_yet_takes_its_id_from_the_config()
    -> Result<(), Box<dyn std::error::Error>> {
        let temporary = recorded_repository()?;
        let root =
            Utf8Path::from_path(temporary.path()).ok_or("the temporary directory is not UTF-8")?;

        let directory = native_tree_directory(root, "cli/native-go-gin-tasks")?;

        assert_eq!(
            directory,
            root.join(NATIVE_TREE_DIRECTORY).join("go-gin/tasks")
        );

        Ok(())
    }
}
