//! The checks of the PHP entries against what Composer installed, on the cases of the 1.x
//! `MatrixCheckTest` and the refusals the binary adds by reading the project itself.

#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use camino::Utf8PathBuf;
use seampact_cli_config::{
    CompatibilityOutcome, ConfiguredTargetEntry, EntryTarget, MatrixCheckLevel,
    check_app_compatibility,
};
use seampact_target::{CodeLanguage, CompatibilityKey, CompatibilityMatrix, Generator};
use serde_json::{Value, json};
use support::{entry_of, stub_target, write_tree};

const INSTALLED_FILE: &str = "vendor/composer/installed.json";

const RUNTIME_FILE: &str = "vendor/seampact/codegen/runtime/RuntimeVersion.php";

/// A PHP entry's `use`, with the runtime package of its target.
#[derive(Clone, Copy)]
struct PhpTarget {
    use_name: &'static str,
    package: &'static str,
}

const LARAVEL: PhpTarget = PhpTarget {
    use_name: "laravel",
    package: "seampact/laravel",
};

const SYMFONY: PhpTarget = PhpTarget {
    use_name: "symfony",
    package: "seampact/symfony",
};

fn generator_of(target: PhpTarget) -> &'static dyn Generator {
    stub_target(
        &[],
        Some(CompatibilityKey::Native {
            language: CodeLanguage::Php,
            package: target.package,
        }),
    )
}

/// An `installed.json` of `frameworks`, with the runtime packages of `target`.
fn installed_json(target: PhpTarget, frameworks: &[(&str, &str)]) -> String {
    let runtimes = [target.package, "seampact/codegen"].map(|name| {
        json!({ "name": name, "version": "dev-develop", "install-path": format!("../{name}") })
    });
    let packages: Vec<Value> = frameworks
        .iter()
        .map(|(name, version)| json!({ "name": name, "version": version }))
        .chain(runtimes)
        .collect();

    json!({ "packages": packages }).to_string()
}

fn runtime_constant(version: &str) -> String {
    format!(
        "<?php\r\nfinal class RuntimeVersion\r\n{{\r\n    public const VERSION = '{version}';\r\n}}\r\n"
    )
}

/// The outcome of one entry of `target`, generating below the root of the tree of `files`.
fn outcome_of(
    target: PhpTarget,
    files: &[(&str, &str)],
    entry_extra: &Value,
    level: MatrixCheckLevel,
) -> CompatibilityOutcome {
    let (_guard, root) = write_tree(files);
    let mut entry = json!({ "id": "server", "use": target.use_name, "api": "tasks" });

    if let (Some(entry), Some(extra)) = (entry.as_object_mut(), entry_extra.as_object()) {
        entry.extend(extra.clone());
    }

    let entry = ConfiguredTargetEntry {
        settings: entry_of(entry),
        root: root.join(Utf8PathBuf::from("app/Contract")),
    };
    let targets = [EntryTarget {
        entry: &entry,
        target: generator_of(target),
    }];

    check_app_compatibility(
        &targets,
        None,
        level,
        &CompatibilityMatrix::parse().expect("the matrix"),
    )
    .expect("an outcome")
}

/// The outcome of one entry in a project that installed `frameworks` and a runtime that serves.
fn installed_outcome(
    target: PhpTarget,
    frameworks: &[(&str, &str)],
    entry_extra: &Value,
    level: MatrixCheckLevel,
) -> CompatibilityOutcome {
    let installed = installed_json(target, frameworks);
    let constant = runtime_constant(generator_of(target).metadata().version);

    outcome_of(
        target,
        &[
            ("composer.json", "{}"),
            (INSTALLED_FILE, &installed),
            (RUNTIME_FILE, &constant),
        ],
        entry_extra,
        level,
    )
}

fn codes(outcome: &CompatibilityOutcome) -> (Vec<&str>, Vec<&str>) {
    (
        outcome.problems.iter().map(|each| &*each.code).collect(),
        outcome.warnings.iter().map(|each| &*each.code).collect(),
    )
}

#[test]
fn a_tested_major_passes_and_an_incompatible_one_is_refused_with_its_reason() {
    let tested = installed_outcome(
        LARAVEL,
        &[("laravel/framework", "v13.38.2")],
        &json!({}),
        MatrixCheckLevel::Error,
    );

    assert_eq!(tested, CompatibilityOutcome::default());

    let refused = installed_outcome(
        LARAVEL,
        &[("laravel/framework", "v12.4.0")],
        &json!({}),
        MatrixCheckLevel::Warning,
    );

    assert_eq!(
        codes(&refused),
        (vec!["config.matrix.incompatible"], vec![])
    );
    assert!(
        refused.problems[0]
            .message
            .starts_with("laravel/framework v12.4.0 is installed, and the target 'laravel' does not work on laravel 12:"),
        "{}",
        refused.problems[0].message
    );
}

#[test]
fn an_untested_major_follows_the_matrix_level_until_the_entry_allows_it() {
    let frameworks = [("laravel/framework", "v14.0.0")];
    let cases = [
        (
            json!({}),
            MatrixCheckLevel::Warning,
            vec![],
            vec!["config.matrix.untested"],
        ),
        (
            json!({}),
            MatrixCheckLevel::Error,
            vec!["config.matrix.untested"],
            vec![],
        ),
        (
            json!({ "allowUntested": ["laravel@14"] }),
            MatrixCheckLevel::Error,
            vec![],
            vec![],
        ),
    ];

    for (entry_extra, level, problems, warnings) in cases {
        let outcome = installed_outcome(LARAVEL, &frameworks, &entry_extra, level);

        assert_eq!(
            codes(&outcome),
            (problems, warnings),
            "{entry_extra} {level:?}"
        );
    }
}

#[test]
fn useless_and_foreign_allow_untested_items_are_named() {
    let outcome = installed_outcome(
        LARAVEL,
        &[("laravel/framework", "v13.38.2")],
        &json!({ "allowUntested": ["laravel@13", "symfony@9"] }),
        MatrixCheckLevel::Warning,
    );

    assert_eq!(
        codes(&outcome),
        (
            vec!["config.matrix.unknown-framework"],
            vec!["config.matrix.allowed-tested"]
        )
    );
}

#[test]
fn a_minor_below_the_floor_is_refused_after_the_incompatible_majors() {
    let cases = [
        ("v7.3.9", "works on symfony 7.4 or later only"),
        ("v6.4.0", "does not work on symfony 6:"),
    ];

    for (version, expected) in cases {
        let outcome = installed_outcome(
            SYMFONY,
            &[("symfony/http-kernel", version)],
            &json!({}),
            MatrixCheckLevel::Warning,
        );

        assert_eq!(
            codes(&outcome),
            (vec!["config.matrix.incompatible"], vec![])
        );

        let message = &outcome.problems[0].message;

        assert!(message.contains(expected), "{message}");
        assert!(
            message.contains(version),
            "the tag Composer shows: {message}"
        );
    }
}

#[test]
fn a_framework_composer_did_not_install_or_that_is_no_release_is_unresolved() {
    for frameworks in [vec![], vec![("laravel/framework", "dev-main")]] {
        let outcome =
            installed_outcome(LARAVEL, &frameworks, &json!({}), MatrixCheckLevel::Warning);

        assert_eq!(
            codes(&outcome),
            (vec!["framework.version.unresolved"], vec![]),
            "{frameworks:?}"
        );
    }
}

#[test]
fn a_project_whose_installed_packages_cannot_be_read_is_refused_with_the_fix() {
    type Case<'case> = (&'case [(&'case str, &'case str)], &'case str, &'case str);

    let cases: [Case<'_>; 5] = [
        (&[], "framework.version.unresolved", "composer install"),
        (
            &[("composer.json", "{}")],
            "framework.version.unresolved",
            "composer install",
        ),
        (
            &[("composer.json", "{")],
            "config.matrix.version-unreadable",
            "composer.json",
        ),
        (
            &[("composer.json", "{}"), (INSTALLED_FILE, "[]")],
            "config.matrix.version-unreadable",
            "installed.json",
        ),
        (
            &[("composer.json", r#"{ "config": { "vendor-dir": "lib" } }"#)],
            "framework.version.unresolved",
            "composer install",
        ),
    ];

    for (files, code, fix) in cases {
        let outcome = outcome_of(LARAVEL, files, &json!({}), MatrixCheckLevel::Warning);

        assert_eq!(codes(&outcome), (vec![code], vec![]), "{files:?}");

        let written = outcome.problems[0].fix.clone();

        assert!(written.contains(fix), "{files:?}: {written}");
    }
}

#[test]
fn the_packages_are_read_from_the_vendor_directory_composer_names() {
    let installed = installed_json(LARAVEL, &[("laravel/framework", "v13.38.2")]);
    let constant = runtime_constant(generator_of(LARAVEL).metadata().version);
    let outcome = outcome_of(
        LARAVEL,
        &[
            ("composer.json", r#"{ "config": { "vendor-dir": "lib" } }"#),
            ("lib/composer/installed.json", &installed),
            ("lib/seampact/codegen/runtime/RuntimeVersion.php", &constant),
        ],
        &json!({}),
        MatrixCheckLevel::Error,
    );

    assert_eq!(outcome, CompatibilityOutcome::default());
}

#[test]
fn a_runtime_that_is_absent_or_of_another_version_is_refused() {
    let framework = ("laravel/framework", "v13.38.2");
    let without_runtime =
        json!({ "packages": [{ "name": framework.0, "version": framework.1 }] }).to_string();
    let installed = installed_json(LARAVEL, &[framework]);
    let other_version = runtime_constant("0.0.1");
    let cases = [
        (without_runtime.as_str(), "", "runtime.missing"),
        (
            &installed,
            other_version.as_str(),
            "runtime.version-mismatch",
        ),
        (&installed, "<?php\n", "config.matrix.version-unreadable"),
    ];

    for (installed, constant, code) in cases {
        let outcome = outcome_of(
            LARAVEL,
            &[
                ("composer.json", "{}"),
                (INSTALLED_FILE, installed),
                (RUNTIME_FILE, constant),
            ],
            &json!({}),
            MatrixCheckLevel::Warning,
        );

        assert_eq!(codes(&outcome), (vec![code], vec![]), "{constant:?}");
    }
}

#[test]
fn a_path_package_without_a_vendor_directory_reads_the_installed_project_above_it() {
    let installed = installed_json(LARAVEL, &[("laravel/framework", "v13.38.2")]);
    let constant = runtime_constant(generator_of(LARAVEL).metadata().version);
    let outcome = outcome_of(
        LARAVEL,
        &[
            ("composer.json", "{}"),
            (INSTALLED_FILE, &installed),
            (RUNTIME_FILE, &constant),
            ("app/composer.json", "{}"),
        ],
        &json!({}),
        MatrixCheckLevel::Error,
    );

    assert_eq!(outcome, CompatibilityOutcome::default());
}

#[test]
fn a_path_package_with_its_own_vendor_directory_wins_over_the_project_above() {
    let above = installed_json(LARAVEL, &[("laravel/framework", "v12.4.0")]);
    let own = installed_json(LARAVEL, &[("laravel/framework", "v13.38.2")]);
    let constant = runtime_constant(generator_of(LARAVEL).metadata().version);
    let outcome = outcome_of(
        LARAVEL,
        &[
            ("composer.json", "{}"),
            (INSTALLED_FILE, &above),
            ("app/composer.json", "{}"),
            (&format!("app/{INSTALLED_FILE}"), &own),
            (&format!("app/{RUNTIME_FILE}"), &constant),
        ],
        &json!({}),
        MatrixCheckLevel::Error,
    );

    assert_eq!(outcome, CompatibilityOutcome::default());
}

#[test]
fn when_no_project_is_installed_the_nearest_one_is_reported() {
    let outcome = outcome_of(
        LARAVEL,
        &[("composer.json", "{}"), ("app/composer.json", "{}")],
        &json!({}),
        MatrixCheckLevel::Warning,
    );

    assert_eq!(
        codes(&outcome),
        (vec!["framework.version.unresolved"], vec![])
    );

    let message = &outcome.problems[0].message;

    assert!(
        message.contains("app/composer.json") && message.contains("app/vendor"),
        "{message}"
    );
}

#[test]
fn an_unreadable_file_met_before_an_installed_project_is_refused_by_name() {
    let cases: [&[(&str, &str)]; 2] = [
        &[("composer.json", "{"), ("app/composer.json", "{}")],
        &[
            ("composer.json", "{}"),
            (INSTALLED_FILE, "["),
            ("app/composer.json", "{}"),
        ],
    ];

    for files in cases {
        let outcome = outcome_of(LARAVEL, files, &json!({}), MatrixCheckLevel::Warning);

        assert_eq!(
            codes(&outcome),
            (vec!["config.matrix.version-unreadable"], vec![]),
            "{files:?}"
        );
    }
}
