//! Command lines no oracle case runs: no command, `--version`, the waiting flags, and a compile
//! error under `lint` and `diff`, and the refusals and warnings of `lint`, `diff` and `bundle`.

use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli::{EXIT_REFUSED, EXIT_SUCCESS, EXIT_USAGE};

mod common;

use common::{TestResult, empty_directory, run};

fn broken_contract_app() -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cli/compile-error/tree")
}

#[test]
fn no_command_is_a_usage_error_that_prints_the_usage() -> TestResult {
    let (exit, io) = run(Utf8Path::new("."), &[])?;

    assert_eq!(exit, EXIT_USAGE);
    assert!(io.stderr.contains("cli.usage"), "{}", io.stderr);
    assert!(
        io.stderr.contains("Usage: seampact <command>"),
        "{}",
        io.stderr
    );

    Ok(())
}

#[test]
fn version_prints_the_version_alone() -> TestResult {
    let (exit, io) = run(Utf8Path::new("."), &["--version"])?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert_eq!(io.stdout, format!("{}\n", env!("CARGO_PKG_VERSION")));
    assert_eq!(io.stderr, "");

    Ok(())
}

#[test]
fn version_refuses_an_argument_it_would_not_read() -> TestResult {
    let (exit, io) = run(Utf8Path::new("."), &["--version", "--config"])?;

    assert_eq!(exit, EXIT_USAGE, "{}", io.stdout);
    assert!(
        io.stderr.contains("`--version` takes no argument."),
        "{}",
        io.stderr
    );
    assert_eq!(io.stdout, "");

    Ok(())
}

#[test]
fn a_flag_that_is_not_available_yet_exits_2_and_says_so() -> TestResult {
    for flag in ["--watch", "--strict", "--source-map", "--strict=true"] {
        let (exit, io) = run(Utf8Path::new("."), &["compile", flag])?;

        assert_eq!(exit, EXIT_USAGE, "{flag}");
        assert!(io.stderr.contains("cli.not-available"), "{flag}");
    }

    Ok(())
}

#[test]
fn lint_exits_non_zero_when_a_contract_has_a_compile_error() -> TestResult {
    let (exit, io) = run(&broken_contract_app(), &["lint"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);

    Ok(())
}

#[test]
fn diff_exits_non_zero_against_a_directory_with_no_ir_file() -> TestResult {
    let (_guard, baseline_path) = empty_directory()?;
    let (exit, io) = run(
        &broken_contract_app(),
        &["diff", "--against", baseline_path.as_str()],
    )?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(io.stderr.contains("diff.against.invalid"), "{}", io.stderr);

    Ok(())
}

/// A copy of the starter app of the `lint-warning` case, its contract changed by `edit`.
fn edited_starter_app(
    edit: impl FnOnce(String) -> String,
) -> Result<(tempfile::TempDir, Utf8PathBuf), Box<dyn std::error::Error>> {
    let starter =
        Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cli/lint-warning/tree");
    let (guard, app) = empty_directory()?;

    fs::create_dir(app.join("contract"))?;
    fs::copy(
        starter.join("seampact.config.yaml"),
        app.join("seampact.config.yaml"),
    )?;

    let contract = fs::read_to_string(starter.join("contract/api.yaml"))?;

    fs::write(app.join("contract/api.yaml"), edit(contract))?;

    Ok((guard, app))
}

#[test]
fn lint_says_nothing_about_a_rule_the_contract_disables() -> TestResult {
    let (_guard, app) = edited_starter_app(|contract| {
        format!("{contract}\nlint:\n  rules: {{ seampact/unused-declaration: disabled }}\n")
    })?;
    let (exit, io) = run(&app, &["lint"])?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert_eq!(io.stderr, "");

    Ok(())
}

#[test]
fn lint_refuses_an_app_config_with_only_a_bundle_source() -> TestResult {
    let (_guard, app) = empty_directory()?;
    let integrity = format!("sha256-{}=", "A".repeat(43));

    fs::write(
        app.join("seampact.config.yaml"),
        format!(
            "sources:\n  contract: {{ package: '@acme/tasks', version: 1.0.0, integrity: '{integrity}' }}\ntargets: []\n"
        ),
    )?;

    let (exit, io) = run(&app, &["lint"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(io.stderr.contains("lint.no-source"), "{}", io.stderr);

    Ok(())
}

#[test]
fn diff_names_every_invalid_file_of_the_baseline_directory() -> TestResult {
    let (_guard, baseline_path) = empty_directory()?;

    fs::write(baseline_path.join("a.ir.json"), "[]")?;
    fs::write(baseline_path.join("b.ir.json"), "oops")?;

    let (_app_guard, app) = edited_starter_app(|contract| contract)?;
    let (exit, io) = run(&app, &["diff", "--against", baseline_path.as_str()])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stderr);
    assert!(io.stderr.contains("a.ir.json"), "{}", io.stderr);
    assert!(io.stderr.contains("b.ir.json"), "{}", io.stderr);

    Ok(())
}

#[test]
fn bundle_without_an_output_is_a_usage_error() -> TestResult {
    let (_guard, app) = edited_starter_app(|contract| contract)?;
    let (exit, io) = run(
        &app,
        &["bundle", "--name", "@acme/notes", "--version", "1.0.0"],
    )?;

    assert_eq!(exit, EXIT_USAGE, "{}", io.stderr);

    Ok(())
}

#[test]
fn bundle_prints_the_compile_warnings_and_still_writes_the_bundle() -> TestResult {
    let (_guard, app) =
        edited_starter_app(|contract| contract.replace("prefix: /v{version}", "prefix: ''"))?;
    let (exit, io) = run(
        &app,
        &[
            "bundle",
            "--out",
            "out",
            "--name",
            "@acme/notes",
            "--version",
            "1.0.0",
        ],
    )?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert!(io.stderr.contains("In source 'notes'"), "{}", io.stderr);
    assert!(io.stderr.contains("warning"), "{}", io.stderr);
    assert!(io.stdout.contains("integrity: sha256-"), "{}", io.stdout);
    assert!(app.join("out").is_dir());

    Ok(())
}
