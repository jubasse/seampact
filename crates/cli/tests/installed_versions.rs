//! `seampact generate` and `check` on a PHP, Python or Go app: the installed versions, those
//! Composer wrote, `--installed` hands over or `go.mod` requires, are checked before anything is
//! written.

use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli::{EXIT_REFUSED, EXIT_SUCCESS};
use seampact_oracle::install_php_packages;
use seampact_target::GENERATOR_VERSION;

mod common;

use common::{TestResult, empty_directory, run};

const LARAVEL_CONTRACT: &str = "../../fixtures/cli/native-laravel-tasks/tree/contract";
const FASTAPI_CONTRACT: &str = "../../fixtures/cli/native-fastapi-tasks/tree/contract";
const DEVICES_CONTRACT: &str = "../../fixtures/cli/native-drf-tasks-devices/tree/contract";

type App = Result<(tempfile::TempDir, Utf8PathBuf), Box<dyn std::error::Error>>;

/// An app of one entry of the target `use_name`, on the contract at `contract`.
fn app_of(use_name: &str, contract: &str) -> App {
    app_writing_into("generated", use_name, contract, "tasks")
}

/// An app of one echo entry that writes the devices api below `out_dir`.
fn echo_app(out_dir: &str) -> App {
    app_writing_into(out_dir, "echo", DEVICES_CONTRACT, "tasksDevices")
}

fn app_writing_into(out_dir: &str, use_name: &str, contract: &str, api: &str) -> App {
    let (guard, app) = empty_directory()?;
    let contract = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(contract);

    fs::write(
        app.join("seampact.config.yaml"),
        format!(
            "outDir: {out_dir}\nopenapi: none\nsources:\n  contract: {{ path: '{contract}' }}\ntargets:\n  - {{ id: api, use: {use_name}, api: {api} }}\n"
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

/// Writes the `go.mod` of `module` into `directory`, requiring the two modules of the runtime.
fn write_go_mod_with_the_runtime(directory: &Utf8Path, module: &str) -> std::io::Result<()> {
    fs::write(
        directory.join("go.mod"),
        format!(
            "module {module}\n\ngo 1.25\n\nrequire (\n\tgithub.com/jubasse/seampact/go/seampact v{GENERATOR_VERSION}\n\tgithub.com/jubasse/seampact/go/seampactecho v{GENERATOR_VERSION}\n)\n"
        ),
    )
}

#[test]
fn an_echo_app_is_generated_only_once_its_go_mod_requires_the_runtime() -> TestResult {
    let (_guard, app) = echo_app("generated")?;

    fs::write(app.join("go.mod"), "module example.com/app\n\ngo 1.25\n")?;

    let (refused_exit, refused_io) = run(&app, &["generate"])?;

    assert_eq!(refused_exit, EXIT_REFUSED, "{}", refused_io.stdout);
    assert!(
        refused_io.stderr.starts_with("runtime.missing"),
        "{}",
        refused_io.stderr
    );
    assert!(
        !app.join("generated").exists(),
        "a refused run writes nothing"
    );

    write_go_mod_with_the_runtime(&app, "example.com/app")?;

    for command in ["generate", "check"] {
        let (exit, io) = run(&app, &[command])?;

        assert_eq!(exit, EXIT_SUCCESS, "{command}: {}", io.stderr);
        assert_eq!(io.stderr, "", "{command}");
    }

    Ok(())
}

#[test]
fn a_nested_go_module_gives_its_own_import_path() -> TestResult {
    let (_guard, app) = echo_app("services/tasks/generated")?;
    let nested = app.join("services/tasks");

    fs::write(app.join("go.mod"), "module example.com/app\n\ngo 1.25\n")?;
    fs::create_dir_all(&nested)?;
    write_go_mod_with_the_runtime(&nested, "example.com/tasks")?;

    let (exit, io) = run(&app, &["generate"])?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);

    let operations = fs::read_to_string(nested.join("generated/api/operations.go"))?;

    assert!(
        operations.contains("\"example.com/tasks/generated/api/schemas\""),
        "{operations}"
    );

    Ok(())
}

#[test]
fn an_output_directory_the_go_command_skips_is_refused() -> TestResult {
    let (_guard, app) = echo_app("_generated")?;

    write_go_mod_with_the_runtime(&app, "example.com/app")?;

    let (exit, io) = run(&app, &["generate"])?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stdout);
    assert!(
        io.stderr.starts_with("out.package.unsupported"),
        "{}",
        io.stderr
    );
    assert!(
        !app.join("_generated").exists(),
        "a refused run writes nothing"
    );

    Ok(())
}
