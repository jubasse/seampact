//! The generate-time check of the runtime package, against an app that installs it at a given
//! version (the run planning reads the version and hands it to the generator).

use crate::refusal_code;
use crate::server_runtime_check::{
    RuntimeGenerator, RuntimeVerdict, SERVER_RUNTIME_PACKAGE, runtime_verdict,
    server_runtime_refusals,
};
use seampact_json::JsonValue;
use seampact_target::{InstalledRuntimes, TargetFailure};
use seampact_target_testing::TestResult;

const GENERATOR: RuntimeGenerator<'static> = RuntimeGenerator {
    package_name: "@seampact/codegen-express",
    package_version: "1.4.2",
};

fn runtimes_with(version: JsonValue) -> InstalledRuntimes {
    let mut runtimes = InstalledRuntimes::default();

    runtimes.insert(SERVER_RUNTIME_PACKAGE.to_owned(), version);

    runtimes
}

#[test]
fn refuses_an_app_that_does_not_install_the_runtime_with_the_install_line() -> TestResult {
    let refusals = server_runtime_refusals(&runtimes_with(JsonValue::Null), &GENERATOR)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, refusal_code::RUNTIME_MISSING);
    assert_eq!(
        refusals[0].message,
        "`@seampact/codegen-express 1.4.2` generates code that imports `@seampact/server-runtime`, which this app does not install."
    );
    assert_eq!(
        refusals[0].fix,
        "Install it as a production dependency at the generator's version: `npm install @seampact/server-runtime@1.4.2`."
    );

    Ok(())
}

#[test]
fn refuses_a_runtime_of_another_major_minor_naming_what_the_generator_writes_for() -> TestResult {
    let refusals = server_runtime_refusals(&runtimes_with(JsonValue::text("1.5.0")), &GENERATOR)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, refusal_code::RUNTIME_VERSION_MISMATCH);
    assert_eq!(
        refusals[0].message,
        "`@seampact/server-runtime 1.5.0` is installed, `@seampact/codegen-express 1.4.2` generates for `1.4.x`."
    );
    assert_eq!(
        refusals[0].fix,
        "Install the runtime at the generator's version (`npm install @seampact/server-runtime@1.4.2`), or move the generator to the runtime's version, `1.5.0`."
    );

    Ok(())
}

#[test]
fn refuses_a_runtime_of_the_same_major_minor_with_a_lower_patch() -> TestResult {
    let refusals = server_runtime_refusals(&runtimes_with(JsonValue::text("1.4.1")), &GENERATOR)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, refusal_code::RUNTIME_VERSION_MISMATCH);
    assert_eq!(
        refusals[0].message,
        "`@seampact/server-runtime 1.4.1` is older than the generator, `@seampact/codegen-express 1.4.2`."
    );
    assert_eq!(
        refusals[0].fix,
        "Install the runtime at `1.4.2` or a later patch: `npm install @seampact/server-runtime@1.4.2`."
    );

    Ok(())
}

#[test]
fn passes_the_generators_version_and_a_later_patch() -> TestResult {
    for version in ["1.4.2", "1.4.9", "1.4.10"] {
        let refusals =
            server_runtime_refusals(&runtimes_with(JsonValue::text(version)), &GENERATOR)?;

        assert!(refusals.is_empty(), "{version} is refused");
    }

    Ok(())
}

#[test]
fn a_version_that_is_no_release_is_of_another_minor() {
    assert_eq!(
        runtime_verdict("1.4.2-beta.1", "1.4.2"),
        RuntimeVerdict::OtherMinor
    );
    assert_eq!(runtime_verdict("1.4", "1.4.2"), RuntimeVerdict::OtherMinor);
    assert_eq!(
        runtime_verdict("1.4.2", "1.4.2.0"),
        RuntimeVerdict::OtherMinor
    );
    assert_eq!(
        runtime_verdict("1.04.2", "1.4.2"),
        RuntimeVerdict::OtherMinor
    );
    assert_eq!(
        runtime_verdict("1.4.2-beta.1", "1.4.2-beta.1"),
        RuntimeVerdict::Serves
    );
}

#[test]
fn compares_patches_as_numbers() {
    assert_eq!(runtime_verdict("1.4.10", "1.4.9"), RuntimeVerdict::Serves);
    assert_eq!(
        runtime_verdict("1.4.9", "1.4.10"),
        RuntimeVerdict::OlderPatch
    );
    assert_eq!(
        runtime_verdict("1.4.99999999999999999999", "1.4.99999999999999999998"),
        RuntimeVerdict::Serves
    );
}

#[test]
fn a_runtime_the_run_planning_did_not_read_or_a_version_that_is_no_text_is_a_bug() {
    let not_read = server_runtime_refusals(&InstalledRuntimes::default(), &GENERATOR);
    let no_text = server_runtime_refusals(&runtimes_with(JsonValue::Bool(true)), &GENERATOR);

    assert!(matches!(not_read, Err(TargetFailure::Internal(_))));
    assert!(matches!(no_text, Err(TargetFailure::Internal(_))));
}
