//! `seampact generate` and `check` on a PHP or Python app: the installed versions, those Composer
//! wrote or `--installed` hands over, are checked before anything is written.

use std::fs;

use camino::Utf8PathBuf;
use seampact_cli::{EXIT_REFUSED, EXIT_SUCCESS};
use seampact_oracle::install_php_packages;
use seampact_target::GENERATOR_VERSION;

mod common;

use common::{TestResult, empty_directory, run};

const LARAVEL_CONTRACT: &str = "../../fixtures/cli/native-laravel-tasks/tree/contract";
const FASTAPI_CONTRACT: &str = "../../fixtures/cli/native-fastapi-tasks/tree/contract";

/// An app of one entry of the target `use_name`, on the contract at `contract`.
fn app_of(
    use_name: &str,
    contract: &str,
) -> Result<(tempfile::TempDir, Utf8PathBuf), Box<dyn std::error::Error>> {
    let (guard, app) = empty_directory()?;
    let contract = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(contract);

    fs::write(
        app.join("seampact.config.yaml"),
        format!(
            "outDir: generated\nopenapi: none\nsources:\n  contract: {{ path: '{contract}' }}\ntargets:\n  - {{ id: api, use: {use_name}, api: tasks }}\n"
        ),
    )?;

    Ok((guard, app))
}

#[test]
fn a_laravel_app_is_generated_only_once_composer_installed_its_packages() -> TestResult {
    let (_guard, app) = app_of("laravel", LARAVEL_CONTRACT)?;
    let (refused_exit, refused_io) = run(&app, &["generate"])?;

    assert_eq!(refused_exit, EXIT_REFUSED, "{}", refused_io.stdout);
    assert!(
        refused_io
            .stderr
            .starts_with("framework.version.unresolved"),
        "{}",
        refused_io.stderr
    );
    assert!(
        !app.join("generated").exists(),
        "a refused run writes nothing"
    );

    install_php_packages(&app)?;

    for command in ["generate", "check"] {
        let (exit, io) = run(&app, &[command])?;

        assert_eq!(exit, EXIT_SUCCESS, "{command}: {}", io.stderr);
        assert_eq!(io.stderr, "", "{command}");
    }

    Ok(())
}

/// The words of `command` with one `--installed` per value.
fn with_installed<'words>(command: &'words str, installed: &'words [String]) -> Vec<&'words str> {
    let options = installed
        .iter()
        .flat_map(|value| ["--installed", value.as_str()]);

    std::iter::once(command).chain(options).collect()
}

#[test]
fn a_fastapi_app_is_generated_only_once_the_launcher_hands_over_fastapi() -> TestResult {
    let (_guard, app) = app_of("fastapi", FASTAPI_CONTRACT)?;
    let mut installed = vec![
        "pypi:seampact-fastapi=2.0.0".to_owned(),
        format!("pypi:seampact-codegen={GENERATOR_VERSION}"),
    ];
    let (refused_exit, refused_io) = run(&app, &with_installed("generate", &installed))?;

    assert_eq!(refused_exit, EXIT_REFUSED, "{}", refused_io.stdout);
    assert!(
        refused_io
            .stderr
            .starts_with("framework.version.unresolved"),
        "{}",
        refused_io.stderr
    );
    assert!(
        !app.join("generated").exists(),
        "a refused run writes nothing"
    );

    installed.extend([
        "pypi:fastapi=0.162.0".to_owned(),
        "pypi:starlette=1.0.0".to_owned(),
    ]);

    for command in ["generate", "check"] {
        let (exit, io) = run(&app, &with_installed(command, &installed))?;

        assert_eq!(exit, EXIT_SUCCESS, "{command}: {}", io.stderr);
        assert_eq!(io.stderr, "", "{command}");
    }

    Ok(())
}
