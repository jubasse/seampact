//! The packages Composer installed for a PHP project: the nearest `composer.json` from a
//! directory up, and the `installed.json` of its vendor directory.

use camino::{Utf8Path, Utf8PathBuf};
use indexmap::IndexMap;
use seampact_json::{JsonValue, object_of, text_of};
use seampact_paths::node_path;

use crate::package_json::{PackageJsonRead, read_package_json};

const COMPOSER_FILE: &str = "composer.json";

const DEFAULT_VENDOR_DIRECTORY: &str = "vendor";

/// Where Composer 2 records what it installed, below the vendor directory.
const INSTALLED_FILE: &str = "composer/installed.json";

/// One package as `installed.json` records it.
#[derive(Debug)]
pub(crate) struct ComposerPackage {
    /// The version Composer shows, such as `v13.38.2`.
    pub(crate) version: String,
    /// The version Composer compares, such as `13.38.2.0`.
    pub(crate) normalized_version: String,
    /// The directory the package is installed in.
    pub(crate) directory: Option<Utf8PathBuf>,
}

/// The packages installed for one project, by name.
#[derive(Debug)]
pub(crate) struct ComposerInstall {
    /// The `installed.json` read.
    pub(crate) installed_file: Utf8PathBuf,
    packages: IndexMap<String, ComposerPackage>,
}

impl ComposerInstall {
    /// The package `name`, `None` when Composer did not install it.
    pub(crate) fn package(&self, name: &str) -> Option<&ComposerPackage> {
        self.packages.get(name)
    }
}

/// Why nothing is known of what a project installed.
#[derive(Debug)]
pub(crate) enum ComposerInstallProblem {
    /// No `composer.json` is in the directory or above it.
    NoProject,
    /// The project has no `installed.json`.
    NotInstalled {
        composer_file: Utf8PathBuf,
        installed_file: Utf8PathBuf,
    },
    /// One of the two files cannot be read or parsed.
    Unreadable { file: Utf8PathBuf, reason: String },
}

/// Reads the packages installed for the project of `directory`, which may not exist yet.
pub(crate) fn read_composer_install(
    directory: &Utf8Path,
) -> Result<ComposerInstall, ComposerInstallProblem> {
    let composer_file = directory
        .ancestors()
        .map(|ancestor| ancestor.join(COMPOSER_FILE))
        .find(|file| file.exists())
        .ok_or(ComposerInstallProblem::NoProject)?;
    let project_directory = node_path::dirname(&composer_file);
    let manifest = read_json(&composer_file)?;
    let vendor_directory = vendor_directory_of(&manifest, &composer_file)?;
    let installed_file =
        node_path::resolve(&project_directory, vendor_directory).join(INSTALLED_FILE);

    if !installed_file.exists() {
        return Err(ComposerInstallProblem::NotInstalled {
            composer_file,
            installed_file,
        });
    }

    let installed = read_json(&installed_file)?;
    let packages = packages_of(&installed, &installed_file)?;

    Ok(ComposerInstall {
        installed_file,
        packages,
    })
}

fn read_json(file: &Utf8Path) -> Result<JsonValue, ComposerInstallProblem> {
    let unreadable = |reason: String| ComposerInstallProblem::Unreadable {
        file: file.to_owned(),
        reason,
    };

    match read_package_json(file).map_err(|error| unreadable(error.to_string()))? {
        PackageJsonRead::Parsed(value) => Ok(value),
        PackageJsonRead::Syntax { message } => {
            Err(unreadable(format!("not valid JSON ({message})")))
        }
    }
}

/// `config.vendor-dir` of `composer.json`, `vendor` when it writes none.
fn vendor_directory_of<'manifest>(
    manifest: &'manifest JsonValue,
    composer_file: &Utf8Path,
) -> Result<&'manifest str, ComposerInstallProblem> {
    let written = object_of(Some(manifest))
        .and_then(|manifest| object_of(manifest.get("config")))
        .and_then(|config| config.get("vendor-dir"));
    let Some(written) = written else {
        return Ok(DEFAULT_VENDOR_DIRECTORY);
    };

    text_of(Some(written)).ok_or_else(|| ComposerInstallProblem::Unreadable {
        file: composer_file.to_owned(),
        reason: "`config.vendor-dir` is not a string".to_owned(),
    })
}

fn packages_of(
    installed: &JsonValue,
    installed_file: &Utf8Path,
) -> Result<IndexMap<String, ComposerPackage>, ComposerInstallProblem> {
    let unreadable = |reason: &str| ComposerInstallProblem::Unreadable {
        file: installed_file.to_owned(),
        reason: reason.to_owned(),
    };
    let Some(JsonValue::Array(items)) =
        object_of(Some(installed)).and_then(|installed| installed.get("packages"))
    else {
        return Err(unreadable(
            "it holds no `packages` list, as Composer 2 writes it",
        ));
    };
    let installed_directory = node_path::dirname(installed_file);

    items
        .iter()
        .map(|item| {
            let member =
                |name: &str| text_of(object_of(Some(item)).and_then(|item| item.get(name)));
            let (Some(name), Some(version)) = (member("name"), member("version")) else {
                return Err(unreadable("a package has no `name` or no `version`"));
            };
            let normalized_version = member("version_normalized")
                .filter(|normalized| !normalized.is_empty())
                .unwrap_or_else(|| version.strip_prefix('v').unwrap_or(version));
            let directory =
                member("install-path").map(|path| node_path::resolve(&installed_directory, path));

            Ok((
                name.to_owned(),
                ComposerPackage {
                    version: version.to_owned(),
                    normalized_version: normalized_version.to_owned(),
                    directory,
                },
            ))
        })
        .collect()
}
