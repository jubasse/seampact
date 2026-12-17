//! The files the Laravel target writes pass `pint --test` with Pint's default `laravel` preset.
//! Ignored by default because it needs Pint: point `PINT_BIN` at a Pint 1.32 binary
//! (`vendor/bin/pint` of `composer require --dev laravel/pint:~1.32.0`) and run
//! `PINT_BIN=<path> cargo test -p seampact-cli --test laravel_pint_clean -- --ignored`.

use std::fs;
use std::process::Command;

use camino::Utf8PathBuf;

mod common;

use common::{TestResult, copy_directory, empty_directory, run};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/cli");
const PINT_VARIABLE: &str = "PINT_BIN";
const CONFIG_FILE: &str = "seampact.config.yaml";
const OUT_DIRECTORY: &str = "app/Generated";
const RENAMED_TARGET: &str = "seampact/laravel";
const TARGET: &str = "laravel";

// A paged api, an all-cookieless api with writes, and the route-table file.
const CASES: [&str; 3] = [
    "native-laravel-tasks",
    "native-laravel-tasks-service",
    "native-laravel-routes-file",
];

fn generate_case(
    case: &str,
) -> Result<(tempfile::TempDir, Utf8PathBuf), Box<dyn std::error::Error>> {
    let (guard, root) = empty_directory()?;

    copy_directory(&Utf8PathBuf::from(FIXTURES).join(case).join("tree"), &root)?;

    let config = fs::read_to_string(root.join(CONFIG_FILE))?;

    fs::write(
        root.join(CONFIG_FILE),
        config.replace(RENAMED_TARGET, TARGET),
    )?;

    let (exit, io) = run(&root, &["generate"])?;

    assert_eq!(exit, 0, "{case}: {}", io.stderr);

    Ok((guard, root))
}

#[test]
#[ignore = "needs pint"]
fn every_laravel_file_passes_pint_with_the_default_preset() -> TestResult {
    let pint = std::env::var(PINT_VARIABLE)
        .map_err(|_| format!("set {PINT_VARIABLE} to the path of a Pint 1.32 binary"))?;

    for case in CASES {
        let (_guard, root) = generate_case(case)?;
        let output = Command::new(&pint)
            .args(["--test", "--preset", "laravel", "-v"])
            .arg(root.join(OUT_DIRECTORY))
            .output()?;

        assert!(
            output.status.success(),
            "{case}: pint reports violations\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}
