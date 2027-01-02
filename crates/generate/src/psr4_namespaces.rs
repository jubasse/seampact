//! The PSR-4 entries of the app's root `composer.json`: the generated PHP is autoloaded like the
//! app's own, so `outDir` must sit at or below one of their directories, and each output
//! directory's namespace follows from the deepest such entry, each directory below it one
//! namespace segment.

use std::fs;
use std::io::ErrorKind;

use camino::{Utf8Component, Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_cli_config::{CliIo, CliProblem, located_problem};
use seampact_json::{JsonValue, items_of, object_of, text_of};
use seampact_paths::{is_inside_or_equal, node_path};

use crate::GenerateError;

/// The environment variable Composer reads the name of its `composer.json` from.
const COMPOSER_VARIABLE: &str = "COMPOSER";

const DEFAULT_COMPOSER_FILE: &str = "composer.json";

const AUTOLOAD_MISSING_CODE: &str = "config.php.autoload-missing";

const NAMESPACE_AMBIGUOUS_CODE: &str = "config.php.namespace-ambiguous";

const NAMESPACE_INVALID_CODE: &str = "config.php.namespace-invalid";

const NAMESPACE_SEPARATOR: char = '\\';

/// Each absolute directory a PSR-4 entry maps, with the namespace prefixes it maps it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Psr4Namespaces {
    composer_file: Utf8PathBuf,
    prefixes_by_directory: IndexMap<Utf8PathBuf, Vec<String>>,
}

impl Psr4Namespaces {
    /// The entries of the app's `composer.json`: the file `COMPOSER` names, else `composer.json`,
    /// in the working directory. A missing or unreadable-as-JSON file holds no entry, as Composer
    /// would read it; `outDir` is then refused as held by none.
    ///
    /// # Errors
    ///
    /// [`GenerateError::Io`] when the file exists and cannot be read.
    pub(crate) fn read(io: &dyn CliIo) -> Result<Self, GenerateError> {
        let named = io
            .environment_variable(COMPOSER_VARIABLE)
            .filter(|name| !name.is_empty());
        let composer_file =
            node_path::resolve(io.cwd(), named.as_deref().unwrap_or(DEFAULT_COMPOSER_FILE));
        let document = match fs::read(&composer_file) {
            Ok(bytes) => serde_json::from_slice::<JsonValue>(&bytes).ok(),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => {
                return Err(GenerateError::Io {
                    path: composer_file.to_string(),
                    message: error.to_string(),
                });
            }
        };

        Ok(Self::from_document(composer_file, document.as_ref()))
    }

    fn from_document(composer_file: Utf8PathBuf, document: Option<&JsonValue>) -> Self {
        let composer_directory = composer_file.parent().unwrap_or(Utf8Path::new("/"));
        let autoload = object_of(object_of(document).and_then(|object| object.get("autoload")));
        let psr4 = object_of(autoload.and_then(|object| object.get("psr-4")));
        let mut prefixes_by_directory: IndexMap<Utf8PathBuf, Vec<String>> = IndexMap::new();

        for (prefix, directories) in psr4.into_iter().flat_map(|object| object.iter()) {
            for directory in directories_of(directories) {
                let prefixes = prefixes_by_directory
                    .entry(node_path::resolve(composer_directory, directory))
                    .or_default();
                let prefix = prefix.trim_end_matches(NAMESPACE_SEPARATOR).to_owned();

                if !prefixes.contains(&prefix) {
                    prefixes.push(prefix);
                }
            }
        }

        Self {
            composer_file,
            prefixes_by_directory,
        }
    }

    /// The refusal of an `outDir` no PSR-4 directory holds, or `None`.
    pub(crate) fn out_dir_problem(
        &self,
        out_dir: &Utf8Path,
        config_name: &str,
    ) -> Option<CliProblem> {
        if self.deepest_directory(out_dir).is_some() {
            return None;
        }

        Some(located_problem(
            AUTOLOAD_MISSING_CODE,
            format!(
                "No PSR-4 `autoload` entry of {} holds `outDir` ({out_dir}), so the generated classes would not load.",
                self.composer_file
            ),
            &format!(
                "Add a PSR-4 entry for the directory, such as \"App\\\\Generated\\\\\": \"{}/\", or set `outDir` below a directory one already maps, then run `composer dump-autoload`.",
                out_dir.file_name().unwrap_or_default()
            ),
            format!("{config_name} outDir"),
        ))
    }

    /// The namespace of `directory`, or the refusal of a directory no PSR-4 entry holds, of one
    /// that two namespaces map, and of a segment that is not a PHP name.
    ///
    /// # Errors
    ///
    /// The boxed [`CliProblem`] that refuses the directory, located at `location`.
    pub(crate) fn namespace_of(
        &self,
        directory: &Utf8Path,
        location: &str,
    ) -> Result<String, Box<CliProblem>> {
        let Some((root, prefixes)) = self.deepest_directory(directory) else {
            return Err(Box::new(self.not_held_problem(directory, location)));
        };

        let [prefix] = prefixes.as_slice() else {
            return Err(Box::new(located_problem(
                NAMESPACE_AMBIGUOUS_CODE,
                format!(
                    "The PSR-4 entries of {} map {root} to several namespaces ({}), so the namespace of {directory} is not one.",
                    self.composer_file,
                    prefixes.join(", ")
                ),
                "Map the directory to one namespace prefix, or set `outDir` below a directory one prefix maps, then run `composer dump-autoload`.",
                location.to_owned(),
            )));
        };

        let segments = segments_below(root, directory);

        if let Some(segment) = segments.iter().find(|segment| !is_identifier(segment)) {
            return Err(Box::new(located_problem(
                NAMESPACE_INVALID_CODE,
                format!(
                    "The output directory {directory} holds the segment '{segment}', which is not a PHP namespace name, so PSR-4 cannot load its classes."
                ),
                "Name the entry's `out`, its id or its api with letters, digits and '_' only.",
                location.to_owned(),
            )));
        }

        let namespace: Vec<&str> = std::iter::once(prefix.as_str())
            .chain(segments.iter().copied())
            .filter(|part| !part.is_empty())
            .collect();

        Ok(namespace.join("\\"))
    }

    // A directory below `outDir` that no entry holds, which the `outDir` check should have
    // refused already.
    fn not_held_problem(&self, directory: &Utf8Path, location: &str) -> CliProblem {
        located_problem(
            AUTOLOAD_MISSING_CODE,
            format!(
                "No PSR-4 `autoload` entry of {} holds {directory}, so the generated classes would not load.",
                self.composer_file
            ),
            "Add a PSR-4 entry for the directory, then run `composer dump-autoload`.",
            location.to_owned(),
        )
    }

    /// The deepest mapped directory at or above `directory`, with its prefixes.
    fn deepest_directory(&self, directory: &Utf8Path) -> Option<(&Utf8Path, &Vec<String>)> {
        let mut deepest: Option<(&Utf8PathBuf, &Vec<String>)> = None;

        for (candidate, prefixes) in &self.prefixes_by_directory {
            let deeper =
                deepest.is_none_or(|(held, _)| candidate.as_str().len() > held.as_str().len());

            if deeper && is_inside_or_equal(candidate, directory) {
                deepest = Some((candidate, prefixes));
            }
        }

        deepest.map(|(candidate, prefixes)| (candidate.as_path(), prefixes))
    }
}

/// The directories one PSR-4 entry maps: its text, or the texts of its list.
fn directories_of(directories: &JsonValue) -> Vec<&str> {
    match directories {
        JsonValue::Array(_) => items_of(Some(directories))
            .iter()
            .filter_map(|item| text_of(Some(item)))
            .collect(),
        other => text_of(Some(other)).into_iter().collect(),
    }
}

pub(crate) fn segments_below<'path>(
    root: &Utf8Path,
    directory: &'path Utf8Path,
) -> Vec<&'path str> {
    let Ok(below) = directory.strip_prefix(root) else {
        return Vec::new();
    };

    below
        .components()
        .filter_map(|component| match component {
            Utf8Component::Normal(segment) => Some(segment),
            _ => None,
        })
        .collect()
}

fn is_identifier(segment: &str) -> bool {
    let mut characters = segment.chars();

    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn namespaces(composer: &str) -> Psr4Namespaces {
        let document: JsonValue = serde_json::from_str(composer).unwrap();

        Psr4Namespaces::from_document(Utf8PathBuf::from("/app/composer.json"), Some(&document))
    }

    const APP: &str =
        r#"{"autoload": {"psr-4": {"App\\": "src/", "App\\Generated\\": ["generated/"]}}}"#;

    #[test]
    fn a_directory_takes_the_namespace_of_its_deepest_entry_and_one_segment_per_folder() {
        let psr4 = namespaces(APP);

        assert_eq!(
            psr4.namespace_of(Utf8Path::new("/app/src"), "entry 'x'")
                .unwrap(),
            "App"
        );
        assert_eq!(
            psr4.namespace_of(Utf8Path::new("/app/generated/Laravel/Tasks"), "entry 'x'")
                .unwrap(),
            "App\\Generated\\Laravel\\Tasks"
        );
    }

    #[test]
    fn an_out_dir_no_entry_holds_is_refused_naming_the_composer_file() {
        let problem = namespaces(APP)
            .out_dir_problem(Utf8Path::new("/app/build"), "seampact.config.ts")
            .unwrap();

        assert_eq!(problem.code, "config.php.autoload-missing");
        assert!(
            problem.message.contains("/app/composer.json"),
            "{}",
            problem.message
        );
        assert_eq!(
            problem.location.as_deref(),
            Some("seampact.config.ts outDir")
        );
        assert!(
            namespaces(APP)
                .out_dir_problem(Utf8Path::new("/app/src/Gen"), "seampact.config.ts")
                .is_none()
        );
    }

    #[test]
    fn a_folder_that_is_not_a_php_name_is_refused() {
        let problem = namespaces(APP)
            .namespace_of(Utf8Path::new("/app/src/laravel-api"), "entry 'laravel-api'")
            .unwrap_err();

        assert_eq!(problem.code, "config.php.namespace-invalid");
        assert!(
            problem.message.contains("'laravel-api'"),
            "{}",
            problem.message
        );
    }

    #[test]
    fn a_directory_two_namespaces_map_is_refused() {
        let psr4 = namespaces(r#"{"autoload": {"psr-4": {"A\\": "src/", "B\\": "src/"}}}"#);
        let problem = psr4
            .namespace_of(Utf8Path::new("/app/src/Out"), "entry 'x'")
            .unwrap_err();

        assert_eq!(problem.code, "config.php.namespace-ambiguous");
        assert!(problem.message.contains("(A, B)"), "{}", problem.message);
    }

    #[test]
    fn a_composer_file_without_autoload_holds_no_directory() {
        let psr4 = Psr4Namespaces::from_document(Utf8PathBuf::from("/app/composer.json"), None);

        assert!(
            psr4.out_dir_problem(Utf8Path::new("/app/src"), "config")
                .is_some()
        );
    }
}
