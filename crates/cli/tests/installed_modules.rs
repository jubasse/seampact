//! `--installed <group:artifact>=<version>` of `seampact generate` and `check`: the versions the
//! build tool resolved feed the runtime, compatibility and Spring Security checks of a Spring app.

use std::fs;

use camino::{Utf8Path, Utf8PathBuf};
use seampact_cli::{EXIT_REFUSED, EXIT_SUCCESS, EXIT_USAGE};

mod common;

use common::{RecordingIo, TestResult, empty_directory, run};

const CONTRACT: &str = "../../fixtures/cli/native-spring-boot-tasks/tree/contract";

const SPRING_BOOT: &str = "org.springframework.boot:spring-boot=4.0.1";

const SECURITY_WEB: &str = "org.springframework.security:spring-security-web=7.0.2";

const SECURITY_CONFIG: &str = "org.springframework.security:spring-security-config=7.0.2";

/// The runtime at the generator's own version, which always serves.
const RUNTIME: &str = concat!(
    "io.github.jubasse.seampact:seampact-spring-runtime=",
    env!("CARGO_PKG_VERSION")
);

const NOT_GIVEN_CODE: &str = "config.matrix.installed-not-given";

/// The generated class only Spring Security on the classpath compiles.
const SECURITY_CLASS_SUFFIX: &str = "SecurityConfiguration.java";

/// An app of one Spring entry; `extra` is added to the config, `options` to the entry's options.
fn spring_app(
    extra: &str,
    entry_extra: &str,
    options: &str,
) -> Result<(tempfile::TempDir, Utf8PathBuf), Box<dyn std::error::Error>> {
    let (guard, app) = empty_directory()?;
    let contract = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(CONTRACT);

    fs::write(
        app.join("seampact.config.yaml"),
        format!(
            "outDir: generated\nopenapi: none\n{extra}sources:\n  contract:\n    path: '{contract}'\ntargets:\n  - id: api\n    use: spring-boot\n    api: tasks\n{entry_extra}    options:\n      package: com.example.api\n{options}"
        ),
    )?;

    Ok((guard, app))
}

/// Runs `command` with one `--installed` for each of `modules`.
fn run_installed(
    app: &Utf8Path,
    command: &str,
    modules: &[&str],
) -> Result<(i32, RecordingIo), Box<dyn std::error::Error>> {
    let mut words = vec![command];

    for module in modules {
        words.extend(["--installed", module]);
    }

    Ok(run(app, &words)?)
}

/// Generates the plain Spring app with `modules`, which must be refused with `code`; its stderr.
fn refused_text(
    modules: &[&str],
    code: &str,
    options: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let (_guard, app) = spring_app("", "", options)?;
    let (exit, io) = run_installed(&app, "generate", modules)?;

    assert_eq!(exit, EXIT_REFUSED, "{}", io.stdout);
    assert!(
        io.stderr.lines().any(|line| line.starts_with(code)),
        "no {code} in {}",
        io.stderr
    );
    assert!(
        !app.join("generated").exists(),
        "a refused run writes nothing"
    );

    Ok(io.stderr)
}

fn has_security_class(directory: &Utf8Path) -> Result<bool, Box<dyn std::error::Error>> {
    for entry in directory.read_dir_utf8()? {
        let entry = entry?;
        let is_found = if entry.file_type()?.is_dir() {
            has_security_class(entry.path())?
        } else {
            entry.file_name().ends_with(SECURITY_CLASS_SUFFIX)
        };

        if is_found {
            return Ok(true);
        }
    }

    Ok(false)
}

#[test]
fn every_module_installed_generates_the_security_beans_without_a_warning() -> TestResult {
    let (_guard, app) = spring_app("", "", "")?;
    let modules = [SPRING_BOOT, RUNTIME, SECURITY_WEB, SECURITY_CONFIG];
    let (exit, io) = run_installed(&app, "generate", &modules)?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert!(!io.stderr.contains("config.matrix"), "{}", io.stderr);
    assert!(has_security_class(&app.join("generated"))?);

    let (check_exit, check_io) = run_installed(&app, "check", &modules)?;

    assert_eq!(check_exit, EXIT_SUCCESS, "{}", check_io.stderr);

    Ok(())
}

#[test]
fn absent_spring_security_turns_its_beans_off() -> TestResult {
    let (_guard, app) = spring_app("", "", "")?;
    let modules = [SPRING_BOOT, RUNTIME];
    let (exit, io) = run_installed(&app, "generate", &modules)?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert!(!has_security_class(&app.join("generated"))?);

    let (check_exit, check_io) = run_installed(&app, "check", &modules)?;

    assert_eq!(check_exit, EXIT_SUCCESS, "{}", check_io.stderr);

    // The versions decide what is generated, so a check without them compares other files.
    let (plain_exit, _) = run(&app, &["check"])?;

    assert_eq!(plain_exit, EXIT_REFUSED);

    Ok(())
}

#[test]
fn no_option_warns_once_and_keeps_the_security_beans() -> TestResult {
    let (_guard, app) = spring_app("", "", "")?;
    let (exit, io) = run(&app, &["generate"])?;

    assert_eq!(exit, EXIT_SUCCESS, "{}", io.stderr);
    assert_eq!(
        io.stderr.matches(NOT_GIVEN_CODE).count(),
        1,
        "{}",
        io.stderr
    );
    assert!(io.stderr.contains("--installed"), "{}", io.stderr);
    assert!(has_security_class(&app.join("generated"))?);

    Ok(())
}

#[test]
fn a_missing_runtime_is_refused() -> TestResult {
    let text = refused_text(&[SPRING_BOOT], "runtime.missing", "")?;

    assert!(text.contains(RUNTIME.replace('=', ":").as_str()), "{text}");

    Ok(())
}

#[test]
fn a_runtime_of_another_version_is_refused() -> TestResult {
    let text = refused_text(
        &[
            SPRING_BOOT,
            "io.github.jubasse.seampact:seampact-spring-runtime=1.1.0",
        ],
        "runtime.version-mismatch",
        "",
    )?;

    assert!(text.contains("seampact-spring-runtime 1.1.0"), "{text}");

    Ok(())
}

#[test]
fn an_incompatible_spring_boot_is_refused() -> TestResult {
    let text = refused_text(
        &["org.springframework.boot:spring-boot=3.5.1", RUNTIME],
        "config.matrix.incompatible",
        "",
    )?;

    assert!(text.contains("spring-boot 3.5.1"), "{text}");

    Ok(())
}

#[test]
fn an_unresolved_spring_boot_is_refused() -> TestResult {
    refused_text(&[RUNTIME], "framework.version.unresolved", "")?;
    refused_text(
        &["org.springframework.boot:spring-boot=snapshot", RUNTIME],
        "framework.version.unresolved",
        "",
    )?;

    Ok(())
}

#[test]
fn an_untested_spring_boot_follows_the_matrix_level() -> TestResult {
    let modules = ["org.springframework.boot:spring-boot=5.0.0", RUNTIME];
    let (_warned_guard, warned_app) = spring_app("", "", "")?;
    let (warned_exit, warned_io) = run_installed(&warned_app, "generate", &modules)?;

    assert_eq!(warned_exit, EXIT_SUCCESS, "{}", warned_io.stderr);
    assert!(
        warned_io.stderr.contains("warning: config.matrix.untested"),
        "{}",
        warned_io.stderr
    );

    let error_level = "checks:\n  matrix: error\n";
    let (_strict_guard, strict_app) = spring_app(error_level, "", "")?;
    let (strict_exit, strict_io) = run_installed(&strict_app, "generate", &modules)?;

    assert_eq!(strict_exit, EXIT_REFUSED, "{}", strict_io.stderr);

    let accepted = "    allowUntested: ['spring-boot@5']\n";
    let (_accepted_guard, accepted_app) = spring_app(error_level, accepted, "")?;
    let (accepted_exit, accepted_io) = run_installed(&accepted_app, "generate", &modules)?;

    assert_eq!(accepted_exit, EXIT_SUCCESS, "{}", accepted_io.stderr);

    Ok(())
}

#[test]
fn security_options_without_their_module_are_refused() -> TestResult {
    refused_text(
        &[SPRING_BOOT, RUNTIME],
        "options.springSecurity.unavailable",
        "      springSecurity: true\n",
    )?;
    refused_text(
        &[SPRING_BOOT, RUNTIME, SECURITY_WEB],
        "options.springSecurity.matchers.unavailable",
        "      springSecurity:\n        matchers: true\n",
    )?;

    Ok(())
}

#[test]
fn a_value_the_option_does_not_take_is_a_usage_error() -> TestResult {
    let (_guard, app) = spring_app("", "", "")?;
    let cases: [(&[&str], &str); 5] = [
        (&["org.example:library=1.0.0"], "'org.example:library'"),
        (&["org.springframework.boot:spring-boot"], "not 'org"),
        (&["org.springframework.boot:spring-boot="], "not 'org"),
        (&["org.springframework.boot:spring-boot=4 0"], "not 'org"),
        (&[SPRING_BOOT, SPRING_BOOT], "twice"),
    ];

    for command in ["generate", "check"] {
        for (modules, expected) in cases {
            let (exit, io) = run_installed(&app, command, modules)?;

            assert_eq!(exit, EXIT_USAGE, "{command} {modules:?}: {}", io.stderr);
            assert!(
                io.stderr.starts_with("cli.usage: `--installed`"),
                "{}",
                io.stderr
            );
            assert!(io.stderr.contains(expected), "{}", io.stderr);
        }
    }

    Ok(())
}
