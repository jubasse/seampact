//! The checks of the Python entries against the distributions the launcher hands over, on the
//! cases of the 1.x `test_matrix_check.py` and the refusals the binary adds for the runtime.

#![allow(
    clippy::expect_used,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use camino::Utf8PathBuf;
use seampact_cli_config::{
    CompatibilityOutcome, ConfiguredTargetEntry, EntryTarget, InstalledModules, MatrixCheckLevel,
    check_app_compatibility,
};
use seampact_target::{
    CodeLanguage, CompatibilityKey, CompatibilityMatrix, Generator, PythonIncompatible,
};
use serde_json::{Value, json};
use support::{entry_of, stub_target};

/// A Python entry's `use`, which is also the runtime distribution of its target.
#[derive(Clone, Copy)]
struct PythonTarget {
    package: &'static str,
}

const FASTAPI: PythonTarget = PythonTarget {
    package: "pypi:seampact-fastapi",
};

const DRF: PythonTarget = PythonTarget {
    package: "pypi:seampact-drf",
};

fn generator_of(target: PythonTarget) -> &'static dyn Generator {
    stub_target(
        &[],
        Some(CompatibilityKey::Native {
            language: CodeLanguage::Python,
            package: target.package,
        }),
    )
}

/// The `--installed` values of `distributions`, as the launcher writes them.
fn values_of(distributions: &[(&str, &str)]) -> Vec<String> {
    distributions
        .iter()
        .map(|(name, version)| format!("pypi:{name}={version}"))
        .collect()
}

/// The outcome of one entry of `target` given the `--installed` values `values`.
fn outcome_of_values(
    target: PythonTarget,
    values: &[String],
    entry_extra: &Value,
    level: MatrixCheckLevel,
    matrix: &CompatibilityMatrix,
) -> CompatibilityOutcome {
    let mut entry = json!({ "id": "server", "use": target.package, "api": "tasks" });

    if let (Some(entry), Some(extra)) = (entry.as_object_mut(), entry_extra.as_object()) {
        entry.extend(extra.clone());
    }

    let entry = ConfiguredTargetEntry {
        settings: entry_of(entry),
        root: Utf8PathBuf::from("app/generated"),
    };
    let targets = [EntryTarget {
        entry: &entry,
        target: generator_of(target),
    }];
    let installed = InstalledModules::parse(values).expect("values the option takes");

    check_app_compatibility(&targets, installed.as_ref(), level, matrix).expect("an outcome")
}

/// The version of the stub target, which a runtime that serves carries.
fn serving_version(target: PythonTarget) -> &'static str {
    generator_of(target).metadata().version
}

/// The outcome of one entry in an environment that holds `frameworks` and a runtime that serves.
fn outcome_of(
    target: PythonTarget,
    frameworks: &[(&str, &str)],
    entry_extra: &Value,
    level: MatrixCheckLevel,
) -> CompatibilityOutcome {
    let runtime = target.package.trim_start_matches("pypi:");
    let mut distributions = frameworks.to_vec();

    distributions.push((runtime, serving_version(target)));
    distributions.push(("seampact-codegen", serving_version(target)));

    outcome_of_values(
        target,
        &values_of(&distributions),
        entry_extra,
        level,
        &CompatibilityMatrix::parse().expect("the matrix"),
    )
}

fn codes(outcome: &CompatibilityOutcome) -> (Vec<&str>, Vec<&str>) {
    (
        outcome.problems.iter().map(|each| &*each.code).collect(),
        outcome.warnings.iter().map(|each| &*each.code).collect(),
    )
}

#[test]
fn the_tested_versions_pass() {
    let outcome = outcome_of(
        FASTAPI,
        &[("fastapi", "0.162.3"), ("starlette", "0.46.2")],
        &json!({}),
        MatrixCheckLevel::Error,
    );

    assert_eq!(outcome, CompatibilityOutcome::default());
}

#[test]
fn a_newer_fastapi_minor_is_untested_until_allow_untested_names_it() {
    let installed = [("fastapi", "0.163.0"), ("starlette", "1.4.0")];

    let warned = outcome_of(FASTAPI, &installed, &json!({}), MatrixCheckLevel::Warning);
    let refused = outcome_of(FASTAPI, &installed, &json!({}), MatrixCheckLevel::Error);
    let allowed = outcome_of(
        FASTAPI,
        &installed,
        &json!({ "allowUntested": ["fastapi@0.163"] }),
        MatrixCheckLevel::Error,
    );

    assert_eq!(codes(&warned), (vec![], vec!["config.matrix.untested"]));
    assert_eq!(codes(&refused), (vec!["config.matrix.untested"], vec![]));
    assert_eq!(allowed, CompatibilityOutcome::default());
    assert!(
        warned.warnings[0]
            .fix
            .contains("allowUntested: [fastapi@0.163]"),
        "{}",
        warned.warnings[0].fix
    );
}

#[test]
fn a_minor_outside_the_tested_minors_of_a_tested_major_follows_the_check_level() {
    let untested = [("djangorestframework", "3.18.0"), ("django", "6.0.4")];
    let tested = [("djangorestframework", "3.18.0"), ("django", "6.1.2")];

    let warned = outcome_of(DRF, &untested, &json!({}), MatrixCheckLevel::Warning);
    let refused = outcome_of(DRF, &untested, &json!({}), MatrixCheckLevel::Error);
    let passed = outcome_of(DRF, &tested, &json!({}), MatrixCheckLevel::Error);

    assert_eq!(
        codes(&warned),
        (vec![], vec!["config.matrix.untested-minor"])
    );
    assert_eq!(
        codes(&refused),
        (vec!["config.matrix.untested-minor"], vec![])
    );
    assert_eq!(passed, CompatibilityOutcome::default());
    assert!(
        refused.problems[0].message.contains("django 5.2, 6.1 only"),
        "{}",
        refused.problems[0].message
    );
}

#[test]
fn a_version_below_the_floor_or_recorded_incompatible_is_refused_at_any_level() {
    let below = outcome_of(
        FASTAPI,
        &[("fastapi", "0.161.0"), ("starlette", "0.45.0")],
        &json!({}),
        MatrixCheckLevel::Warning,
    );

    assert_eq!(
        codes(&below),
        (
            vec!["config.matrix.incompatible", "config.matrix.incompatible"],
            vec![]
        )
    );

    let mut matrix = CompatibilityMatrix::parse().expect("the matrix");

    for record in &mut matrix.python_targets {
        record.framework.incompatible.push(PythonIncompatible {
            unit: "0.170".to_owned(),
            reason: "it drops the router.".to_owned(),
        });
    }

    let incompatible = outcome_of_values(
        FASTAPI,
        &values_of(&[
            ("fastapi", "0.170.0"),
            ("starlette", "1.0.0"),
            ("seampact-fastapi", serving_version(FASTAPI)),
            ("seampact-codegen", serving_version(FASTAPI)),
        ]),
        &json!({}),
        MatrixCheckLevel::Warning,
        &matrix,
    );

    assert_eq!(
        codes(&incompatible),
        (vec!["config.matrix.incompatible"], vec![])
    );
    assert!(
        incompatible.problems[0]
            .message
            .ends_with("does not work on fastapi 0.170: it drops the router."),
        "{}",
        incompatible.problems[0].message
    );
}

#[test]
fn an_absent_framework_or_an_unreadable_version_is_named() {
    let cases: [(&[(&str, &str)], &str); 2] = [
        (&[("fastapi", "0.162.0")], "starlette is not installed"),
        (
            &[("fastapi", "0.162.0"), ("starlette", "1")],
            "starlette '1' is installed",
        ),
    ];

    for (installed, expected) in cases {
        let outcome = outcome_of(FASTAPI, installed, &json!({}), MatrixCheckLevel::Warning);

        assert_eq!(
            codes(&outcome),
            (vec!["framework.version.unresolved"], vec![]),
            "{installed:?}"
        );
        assert!(
            outcome.problems[0].message.starts_with(expected),
            "{}",
            outcome.problems[0].message
        );
    }
}

#[test]
fn an_allow_untested_item_of_another_framework_or_a_tested_unit_is_reported() {
    let installed = [("fastapi", "0.162.0"), ("starlette", "0.46.0")];

    let foreign = outcome_of(
        FASTAPI,
        &installed,
        &json!({ "allowUntested": ["django@5"] }),
        MatrixCheckLevel::Error,
    );
    let useless = outcome_of(
        FASTAPI,
        &installed,
        &json!({ "allowUntested": ["fastapi@0.162", "starlette@1"] }),
        MatrixCheckLevel::Error,
    );

    assert_eq!(
        codes(&foreign),
        (vec!["config.matrix.unknown-framework"], vec![])
    );
    assert_eq!(
        codes(&useless),
        (
            vec![],
            vec![
                "config.matrix.allowed-tested",
                "config.matrix.allowed-tested"
            ]
        )
    );
}

#[test]
fn a_run_given_no_distribution_warns_that_nothing_is_checked() {
    let jvm_only = ["org.springframework.boot:spring-boot=4.0.1".to_owned()];

    for values in [&[][..], &jvm_only[..]] {
        let outcome = outcome_of_values(
            FASTAPI,
            values,
            &json!({}),
            MatrixCheckLevel::Error,
            &CompatibilityMatrix::parse().expect("the matrix"),
        );

        assert_eq!(
            codes(&outcome),
            (vec![], vec!["config.matrix.installed-not-given"]),
            "{values:?}"
        );
    }
}

#[test]
fn an_absent_or_another_runtime_is_refused() {
    let cases = [
        (
            vec![("seampact-codegen", serving_version(FASTAPI))],
            "runtime.missing",
            "`seampact-fastapi`",
        ),
        (
            vec![("seampact-fastapi", serving_version(FASTAPI))],
            "runtime.missing",
            "`seampact-codegen`",
        ),
        (
            vec![
                ("seampact-fastapi", serving_version(FASTAPI)),
                ("seampact-codegen", "1.1.0"),
            ],
            "runtime.version-mismatch",
            "`seampact-codegen 1.1.0`",
        ),
    ];

    for (runtimes, code, expected) in cases {
        let mut installed = vec![("fastapi", "0.162.0"), ("starlette", "0.46.0")];

        installed.extend(runtimes);

        let outcome = outcome_of_values(
            FASTAPI,
            &values_of(&installed),
            &json!({}),
            MatrixCheckLevel::Warning,
            &CompatibilityMatrix::parse().expect("the matrix"),
        );

        assert_eq!(codes(&outcome), (vec![code], vec![]), "{installed:?}");
        assert!(
            outcome.problems[0].message.contains(expected),
            "{}",
            outcome.problems[0].message
        );
    }
}

#[test]
fn a_distribution_no_check_reads_is_refused_with_those_that_are() {
    let refused = InstalledModules::parse(&["pypi:flask=3.0.0".to_owned()])
        .expect_err("a distribution no check reads")
        .to_string();

    assert!(refused.contains("'pypi:flask'"), "{refused}");
    assert!(refused.contains("pypi:django-ninja"), "{refused}");
    assert!(!refused.contains("org.springframework"), "{refused}");
}

#[test]
fn a_version_below_the_floor_is_told_the_floor_and_the_tested_versions() {
    let outcome = outcome_of(
        FASTAPI,
        &[("fastapi", "0.161.0"), ("starlette", "0.46.2")],
        &json!({}),
        MatrixCheckLevel::Warning,
    );

    assert_eq!(
        outcome.problems[0].fix,
        "Install fastapi 0.162 or later (tested versions: 0.162)."
    );
}
