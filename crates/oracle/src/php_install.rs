//! The installed packages a PHP app of the harness holds, which `generate` and `check` read.

use std::fs;

use camino::Utf8Path;

const COMPOSER_FILE: &str = "composer.json";

/// Its autoload maps every directory below the root, so any `outDir` loads.
const BARE_PROJECT: &str =
    r#"{ "name": "seampact/harness-app", "autoload": { "psr-4": { "App\\": "" } } }"#;

/// A tested version of each framework a PHP target generates for.
const FRAMEWORKS: [(&str, &str); 3] = [
    ("api-platform/symfony", "v5.0.0"),
    ("laravel/framework", "v13.48.0"),
    ("symfony/http-kernel", "v8.1.0"),
];

/// The seampact runtime packages; a checkout installs them as `dev-*`.
const RUNTIMES: [&str; 4] = [
    "seampact/api-platform",
    "seampact/codegen",
    "seampact/laravel",
    "seampact/symfony",
];

const RUNTIME_VERSION_FILE: &str = "vendor/seampact/codegen/runtime/RuntimeVersion.php";

/// Writes into `root` what Composer installs for a PHP app, its runtime at this build's version,
/// and a `composer.json` when `root` holds none.
///
/// # Errors
///
/// A message naming the file that cannot be written.
pub fn install_php_packages(root: &Utf8Path) -> Result<(), String> {
    let frameworks = FRAMEWORKS
        .iter()
        .map(|(name, version)| serde_json::json!({ "name": name, "version": version }));
    let runtimes = RUNTIMES.iter().map(|name| {
        serde_json::json!({
            "name": name,
            "version": "dev-develop",
            "install-path": format!("../{name}"),
        })
    });
    let packages: Vec<serde_json::Value> = frameworks.chain(runtimes).collect();
    let installed = serde_json::json!({ "packages": packages }).to_string();
    let constant = format!(
        "<?php\nfinal class RuntimeVersion\n{{\n    public const VERSION = '{}';\n}}\n",
        env!("CARGO_PKG_VERSION")
    );

    if !root.join(COMPOSER_FILE).exists() {
        write(&root.join(COMPOSER_FILE), BARE_PROJECT)?;
    }

    write(&root.join("vendor/composer/installed.json"), &installed)?;
    write(&root.join(RUNTIME_VERSION_FILE), &constant)
}

fn write(file: &Utf8Path, text: &str) -> Result<(), String> {
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)
            .map_err(|error| format!("cannot create {directory}: {error}"))?;
    }

    fs::write(file, text).map_err(|error| format!("cannot write {file}: {error}"))
}
