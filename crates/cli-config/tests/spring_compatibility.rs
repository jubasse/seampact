//! The runtime check of the Spring Boot entries at a released generator version, which the
//! command line tests cannot give: the binary they run is at the workspace's own version.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use camino::Utf8PathBuf;
use seampact_cli_config::{
    CompatibilityOutcome, ConfiguredTargetEntry, EntryTarget, InstalledModules, JvmModule,
    MatrixCheckLevel, check_app_compatibility, options_with_spring_security_default,
};
use seampact_gen_probe::{PROBE_SERVER, Probe};
use seampact_target::{
    CodeLanguage, CompatibilityKey, CompatibilityMatrix, Generator, TargetMetadata,
};
use serde_json::json;
use support::entry_of;

const GENERATOR_VERSION: &str = "1.4.2";

const TARGET_PACKAGE: &str = "io.github.jubasse.seampact:seampact-spring-boot";

/// The outcome of one Spring entry on a tested Spring Boot with the runtime `runtime_version`.
fn outcome_with_runtime(runtime_version: &str) -> CompatibilityOutcome {
    let metadata = TargetMetadata {
        version: GENERATOR_VERSION,
        compatibility: Some(CompatibilityKey::Native {
            language: CodeLanguage::Java,
            package: TARGET_PACKAGE,
        }),
        ..*PROBE_SERVER.metadata()
    };
    let entry = ConfiguredTargetEntry {
        settings: entry_of(json!({ "id": "server", "use": "spring-boot", "api": "tasks" })),
        root: Utf8PathBuf::from("app/generated"),
    };
    let targets = [EntryTarget {
        entry: &entry,
        target: Box::leak(Box::new(Probe::new(metadata))),
    }];
    let installed = InstalledModules::parse(&[
        format!("{}=4.0.1", JvmModule::SpringBoot.coordinates()),
        format!(
            "{}={runtime_version}",
            JvmModule::SpringRuntime.coordinates()
        ),
    ])
    .expect("modules the option takes");

    check_app_compatibility(
        &targets,
        installed.as_ref(),
        MatrixCheckLevel::Error,
        &CompatibilityMatrix::parse().expect("the matrix"),
    )
    .expect("an outcome")
}

#[test]
fn distributions_alone_say_nothing_of_the_classpath() {
    let entry = ConfiguredTargetEntry {
        settings: entry_of(json!({ "id": "server", "use": "spring-boot", "api": "tasks" })),
        root: Utf8PathBuf::from("app/generated"),
    };
    let metadata = TargetMetadata {
        compatibility: Some(CompatibilityKey::Native {
            language: CodeLanguage::Java,
            package: TARGET_PACKAGE,
        }),
        ..*PROBE_SERVER.metadata()
    };
    let targets = [EntryTarget {
        entry: &entry,
        target: Box::leak(Box::new(Probe::new(metadata))),
    }];
    let installed = InstalledModules::parse(&["pypi:fastapi=0.162.0".to_owned()])
        .expect("values the option takes");
    let matrix = CompatibilityMatrix::parse().expect("the matrix");

    let outcome = check_app_compatibility(
        &targets,
        installed.as_ref(),
        MatrixCheckLevel::Error,
        &matrix,
    )
    .expect("an outcome");

    assert_eq!(outcome.problems, []);
    assert_eq!(outcome.warnings.len(), 1, "{outcome:?}");
    assert_eq!(
        outcome.warnings[0].code,
        "config.matrix.installed-not-given"
    );
    assert_eq!(
        options_with_spring_security_default(&targets[0], installed.as_ref(), &matrix),
        None,
        "Spring Security is not switched off"
    );
}

#[test]
fn the_generators_version_and_a_later_patch_serve() {
    for version in ["1.4.2", "1.4.10"] {
        assert_eq!(
            outcome_with_runtime(version),
            CompatibilityOutcome::default(),
            "runtime {version}"
        );
    }
}

#[test]
fn another_minor_an_older_patch_and_a_prerelease_are_refused() {
    let cases = [
        ("1.5.0", "generates for `1.4.x`"),
        ("1.3.9", "generates for `1.4.x`"),
        ("2.4.2", "generates for `1.4.x`"),
        ("1.4.3-beta.1", "generates for `1.4.x`"),
        ("1.4.1", "is older than the generator"),
    ];

    for (version, expected) in cases {
        let outcome = outcome_with_runtime(version);
        let [problem] = outcome.problems.as_slice() else {
            panic!("one problem for {version}: {outcome:?}");
        };

        assert_eq!(problem.code, "runtime.version-mismatch");
        assert!(problem.message.contains(expected), "{}", problem.message);
    }
}
