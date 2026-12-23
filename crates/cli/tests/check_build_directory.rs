//! `seampact check --build-directory`: a fresh checkout has no generated file under the build
//! directory, which is no drift; a file that is there and differs, or is stale, still is.

use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli::{EXIT_REFUSED, EXIT_SUCCESS, EXIT_USAGE};

mod common;

use common::{TestResult, empty_directory, run};

const CHECK: [&str; 3] = ["check", "--build-directory", "build"];

const CONTRACT: &str = "../../fixtures/cli/native-spring-boot-tasks/tree/contract";

const OUTPUT_DIRECTORY: &str = "build/generated/seampact/api";

const MANIFEST_FILE: &str = ".seampact-manifest.json";

/// Writes the app config, its one entry generating in `out_directory`.
fn write_config(app: &Utf8Path, out_directory: &str) -> TestResult {
    let contract = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(CONTRACT);

    fs::write(
        app.join("seampact.config.yaml"),
        format!(
            "outDir: {out_directory}\nopenapi: none\nsources:\n  contract:\n    path: '{contract}'\ntargets:\n  - id: api\n    use: spring-boot\n    api: tasks\n    options:\n      package: com.example.api\n"
        ),
    )?;

    Ok(())
}

/// The generated Java files, as the manifest records them.
fn generated_files(app: &Utf8Path) -> Result<Vec<Utf8PathBuf>, Box<dyn std::error::Error>> {
    let directory = app.join(OUTPUT_DIRECTORY);
    let manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(directory.join(MANIFEST_FILE))?)?;
    let files = manifest
        .get("files")
        .and_then(serde_json::Value::as_array)
        .ok_or("the manifest lists its files")?
        .iter()
        .filter_map(|file| file.get("path")?.as_str())
        .map(|path| directory.join(path))
        .collect();

    Ok(files)
}

#[test]
fn missing_files_under_the_build_directory_are_no_drift() -> TestResult {
    let (_guard, app) = empty_directory()?;

    write_config(&app, "build/generated/seampact")?;

    let (exit, io) = run(&app, &CHECK)?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert!(
        io.stdout.contains("its missing files are not compared"),
        "{}",
        io.stdout
    );

    let (plain_exit, plain_io) = run(&app, &["check"])?;

    assert_eq!(plain_exit, EXIT_REFUSED, "{}", plain_io.stdout);

    Ok(())
}

#[test]
fn missing_files_outside_the_build_directory_are_a_drift() -> TestResult {
    let (_guard, app) = empty_directory()?;

    write_config(&app, "src/main/java")?;

    let (exit, io) = run(&app, &CHECK)?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stdout);
    assert!(io.stderr.contains("(missing)"), "{}", io.stderr);

    Ok(())
}

#[test]
fn a_changed_file_is_a_drift_though_another_one_is_missing() -> TestResult {
    let (_guard, app) = empty_directory()?;

    write_config(&app, "build/generated/seampact")?;
    run(&app, &["generate"])?;

    let files = generated_files(&app)?;
    let [removed, changed, ..] = files.as_slice() else {
        return Err("the target writes several files".into());
    };

    fs::remove_file(removed)?;

    let (missing_exit, missing_io) = run(&app, &CHECK)?;

    assert_eq!(missing_exit, EXIT_SUCCESS, "{}", missing_io.stderr);

    fs::write(changed, "// edited\n")?;

    let (exit, io) = run(&app, &CHECK)?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stdout);
    assert!(io.stderr.contains("check.generated.drift"), "{}", io.stderr);

    Ok(())
}

#[test]
fn a_stale_file_is_a_drift() -> TestResult {
    let (_guard, app) = empty_directory()?;

    write_config(&app, "build/generated/seampact")?;
    run(&app, &["generate"])?;

    let config_file = app.join("seampact.config.yaml");
    let other_package =
        fs::read_to_string(&config_file)?.replace("com.example.api", "com.example.moved");

    fs::write(&config_file, other_package)?;

    let (exit, io) = run(&app, &CHECK)?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stdout);
    assert!(io.stderr.contains("(stale:"), "{}", io.stderr);
    assert!(!io.stderr.contains("(missing)"), "{}", io.stderr);

    Ok(())
}

#[test]
fn an_empty_build_directory_is_a_usage_error() -> TestResult {
    let (exit, io) = run(Utf8Path::new("."), &["check", "--build-directory="])?;

    assert_eq!(exit, EXIT_USAGE);
    assert!(io.stderr.contains("--build-directory"), "{}", io.stderr);

    Ok(())
}
