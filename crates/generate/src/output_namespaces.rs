//! The namespace of each native entry's output directory, read from its language's project file.
//!
//! PHP reads the PSR-4 entries of the app's `composer.json`; Go reads the `go.mod` above the
//! directory; Python needs none; Java names its package in the target's options and needs none;
//! another native language is refused by name until its resolver exists.

use camino::Utf8Path;
use seampact_cli_config::{CliIo, CliProblem, LoadedAppConfig, entry_where, located_problem};
use seampact_target::{CodeLanguage, CompatibilityKey};

use crate::GenerateError;
use crate::go_import_path;
use crate::planned_entry::PlannedEntry;
use crate::psr4_namespaces::Psr4Namespaces;

const NO_RESOLVER_CODE: &str = "config.namespace.language-unsupported";

/// What the project of an app says of one output directory.
#[derive(Debug, Clone, Default)]
pub(crate) struct OutputPlace {
    /// The namespace, or the import path, of the directory.
    pub(crate) namespace: Option<String>,
    /// The directory below the one of `go.mod`; for a Go entry only.
    pub(crate) path_below_module: Option<String>,
}

/// What decides the namespace of an output directory, per native language.
#[derive(Debug, Clone)]
pub(crate) struct OutputNamespaces {
    composer: Option<Psr4Namespaces>,
}

impl OutputNamespaces {
    /// The resolvers the planned entries need, with the problems of the entries and the `outDir`
    /// they cannot resolve added to `problems`; none when no entry is native.
    ///
    /// # Errors
    ///
    /// [`GenerateError::Io`] when a project file exists and cannot be read.
    pub(crate) fn read(
        config: &LoadedAppConfig,
        planned: &[PlannedEntry],
        io: &dyn CliIo,
        problems: &mut Vec<CliProblem>,
    ) -> Result<Option<Self>, GenerateError> {
        let languages: Vec<(&PlannedEntry, CodeLanguage)> = planned
            .iter()
            .filter_map(|entry| native_language_of(entry).map(|language| (entry, language)))
            .collect();

        if languages.is_empty() {
            return Ok(None);
        }

        problems.extend(
            languages
                .iter()
                .filter_map(|(entry, language)| no_resolver_problem(entry, *language)),
        );

        let composer = if languages
            .iter()
            .any(|(_, language)| *language == CodeLanguage::Php)
        {
            let composer = Psr4Namespaces::read(io)?;

            problems.extend(composer.out_dir_problem(&config.out_dir, config.file.as_str()));

            Some(composer)
        } else {
            None
        };

        Ok(Some(Self { composer }))
    }

    /// The place of `directory` for `entry`; empty for an entry that is not native.
    ///
    /// # Errors
    ///
    /// The boxed [`CliProblem`] that refuses the directory, located at `location`.
    pub(crate) fn place_of(
        &self,
        entry: &PlannedEntry,
        directory: &Utf8Path,
        location: &str,
    ) -> Result<OutputPlace, Box<CliProblem>> {
        match (native_language_of(entry), &self.composer) {
            (Some(CodeLanguage::Php), Some(composer)) => Ok(OutputPlace {
                namespace: Some(composer.namespace_of(directory, location)?),
                path_below_module: None,
            }),
            (Some(CodeLanguage::Go), _) => {
                let place = go_import_path::go_place_of(directory, location)?;

                Ok(OutputPlace {
                    namespace: Some(place.import_path),
                    path_below_module: Some(place.path_below_module),
                })
            }
            _ => Ok(OutputPlace::default()),
        }
    }
}

/// The language `entry`'s target generates, when it is a native one.
fn native_language_of(entry: &PlannedEntry) -> Option<CodeLanguage> {
    match entry.target.metadata().compatibility {
        Some(CompatibilityKey::Native { language, .. }) => Some(language),
        Some(CompatibilityKey::Server(_) | CompatibilityKey::Client(_)) | None => None,
    }
}

fn no_resolver_problem(entry: &PlannedEntry, language: CodeLanguage) -> Option<CliProblem> {
    // Python modules import each other relatively, and a Java target reads its package from its own
    // `package` option, so neither needs a namespace. PHP and Go read theirs from the project.
    if matches!(
        language,
        CodeLanguage::Php | CodeLanguage::Go | CodeLanguage::Python | CodeLanguage::Java
    ) {
        return None;
    }

    Some(located_problem(
        NO_RESOLVER_CODE,
        format!(
            "Target '{}' generates {}, whose output namespace seampact cannot read from the project yet.",
            entry.settings.id,
            language.display_name()
        ),
        "Use a target of a language seampact resolves, or wait for this language's generator to land.",
        entry_where(&entry.settings.id, None),
    ))
}
