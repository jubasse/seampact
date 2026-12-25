//! The generate-time check of the runtime package, against an app that installs it at a given
//! version (the run planning reads the version and hands it to the generator).

use crate::refusal_code;
use crate::server_runtime_check::{
    RuntimeGenerator, SERVER_RUNTIME_PACKAGE, server_runtime_refusals,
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

// The shared vectors of `fixtures/vectors/`, which the boot checks of the runtimes read too.
#[test]
fn gives_the_verdict_of_every_shared_version_vector() -> TestResult {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/vectors/runtime-versions.json"
    );
    let file: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
    let vectors = file["vectors"].as_array().ok_or("no vectors array")?;

    assert_ne!(vectors.len(), 0, "no version vector");

    for vector in vectors {
        let installed = vector["installed"].as_str().ok_or("no installed version")?;
        let generator = RuntimeGenerator {
            package_name: GENERATOR.package_name,
            package_version: vector["generator"].as_str().ok_or("no generator version")?,
        };
        let serves = vector["serves"].as_bool().ok_or("no serves verdict")?;
        let refusals =
            server_runtime_refusals(&runtimes_with(JsonValue::text(installed)), &generator)?;

        assert_eq!(refusals.is_empty(), serves, "{vector}");
    }

    Ok(())
}

#[test]
fn a_runtime_the_run_planning_did_not_read_or_a_version_that_is_no_text_is_a_bug() {
    let not_read = server_runtime_refusals(&InstalledRuntimes::default(), &GENERATOR);
    let no_text = server_runtime_refusals(&runtimes_with(JsonValue::Bool(true)), &GENERATOR);

    assert!(matches!(not_read, Err(TargetFailure::Internal(_))));
    assert!(matches!(no_text, Err(TargetFailure::Internal(_))));
}
