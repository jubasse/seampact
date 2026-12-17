//! Every file path a diagnostic shows is relative to the directory of the app config, whatever
//! the working directory, with `/` separators; a file of a fetched bundle shows under the bundle's
//! name.

use std::fs;

use camino::Utf8Path;
use seampact_cli::EXIT_REFUSED;

mod common;

use common::{TestResult, empty_directory, run};

const APP_CONFIG: &str = "sources:\n  notes:\n    path: ./contract\ntargets:\n  - id: types\n    use: \"@seampact/codegen-ts\"\n    apis: [notes]\n";

const BROKEN_CONTRACT: &str = "api:\n  name: notes\n  version: 1\n  kind: nonsense\n  maturity: provisional\n  summary: A notes api.\n";

fn write(directory: &Utf8Path, name: &str, text: &str) -> TestResult {
    let file = directory.join(name);

    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }

    fs::write(file, text)?;

    Ok(())
}

#[test]
fn a_config_problem_names_the_config_from_its_own_directory() -> TestResult {
    let (_guard, root) = empty_directory()?;

    write(&root, "proj/seampact.config.yaml", "sources: 5\n")?;

    let (exit, io) = run(&root, &["compile", "--config", "proj/seampact.config.yaml"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(io.stderr.contains(" seampact.config.yaml"), "{}", io.stderr);
    assert!(!io.stderr.contains("proj/"), "{}", io.stderr);

    Ok(())
}

#[test]
fn a_missing_config_is_named_as_typed_from_the_working_directory() -> TestResult {
    let (_guard, root) = empty_directory()?;

    let (exit, io) = run(&root, &["compile", "--config", "proj/nowhere.yaml"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(
        io.stderr.contains("No app config at proj/nowhere.yaml."),
        "{}",
        io.stderr
    );

    Ok(())
}

#[test]
fn a_missing_config_beside_the_working_directory_is_named_by_its_file() -> TestResult {
    let (_guard, root) = empty_directory()?;

    let (exit, io) = run(&root, &["compile", "--config", "nowhere.yaml"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(
        io.stderr.contains("No app config at nowhere.yaml."),
        "{}",
        io.stderr
    );

    Ok(())
}

#[test]
fn a_load_diagnostic_names_its_file_from_the_config_directory() -> TestResult {
    let (_guard, root) = empty_directory()?;

    write(&root, "proj/seampact.config.yaml", APP_CONFIG)?;
    write(&root, "proj/contract/api.yaml", BROKEN_CONTRACT)?;

    let (exit, io) = run(&root, &["compile", "--config", "proj/seampact.config.yaml"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(
        io.stderr
            .starts_with("In source 'notes' (contract):\ncontract/api.yaml:4:3: error "),
        "{}",
        io.stderr
    );

    Ok(())
}

#[test]
fn a_lint_diagnostic_names_its_file_from_the_config_directory() -> TestResult {
    let (_guard, root) = empty_directory()?;

    write(&root, "proj/seampact.config.yaml", APP_CONFIG)?;
    write(&root, "proj/contract/api.yaml", BROKEN_CONTRACT)?;

    let (_exit, io) = run(&root, &["lint", "--config", "proj/seampact.config.yaml"])?;

    assert!(
        io.stderr.contains("contract/api.yaml:4:3: error "),
        "{}",
        io.stderr
    );

    Ok(())
}

#[test]
fn a_monorepo_app_config_is_named_from_the_root_config_directory() -> TestResult {
    let (_guard, root) = empty_directory()?;

    write(&root, "proj/seampact.config.yaml", "apps: [apps/notes]\n")?;
    write(
        &root,
        "proj/apps/notes/seampact.config.yaml",
        "sources: 5\n",
    )?;

    let (exit, io) = run(
        &root,
        &["generate", "--config", "proj/seampact.config.yaml"],
    )?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(
        io.stderr.contains("apps/notes/seampact.config.yaml"),
        "{}",
        io.stderr
    );
    assert!(!io.stderr.contains("proj/"), "{}", io.stderr);

    Ok(())
}

#[test]
fn a_file_of_a_fetched_bundle_shows_under_the_bundle_name() -> TestResult {
    let (_guard, root) = empty_directory()?;
    let package = "proj/node_modules/@acme/notes";

    write(
        &root,
        "proj/seampact.config.yaml",
        "sources:\n  shop: { package: '@acme/notes', version: 1.0.0 }\ntargets:\n  - id: types\n    use: \"@seampact/codegen-ts\"\n    apis: [notes]\n",
    )?;
    write(
        &root,
        &format!("{package}/package.json"),
        "{ \"name\": \"@acme/notes\", \"version\": \"1.0.0\" }\n",
    )?;
    write(
        &root,
        &format!("{package}/seampact-bundle.json"),
        "{ not json\n",
    )?;

    let (exit, io) = run(&root, &["compile", "--config", "proj/seampact.config.yaml"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(
        io.stderr.contains("shop/seampact-bundle.json"),
        "{}",
        io.stderr
    );

    Ok(())
}
