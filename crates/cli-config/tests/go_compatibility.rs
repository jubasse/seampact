//! The check that a Go app requires the runtime modules of its entry's target, at the generator's
//! version.

#![allow(
    clippy::expect_used,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use camino::Utf8PathBuf;
use seampact_cli_config::{
    CliProblem, ConfiguredTargetEntry, EntryTarget, MatrixCheckLevel, check_app_compatibility,
};
use seampact_target::{CodeLanguage, CompatibilityKey, CompatibilityMatrix, Generator};
use serde_json::json;
use support::{entry_of, stub_target, write_tree};

const CORE: &str = "github.com/jubasse/seampact/go/seampact";

const ADAPTER: &str = "github.com/jubasse/seampact/go/seampactecho";

fn echo_target() -> &'static dyn Generator {
    stub_target(
        &[],
        Some(CompatibilityKey::Native {
            language: CodeLanguage::Go,
            package: ADAPTER,
        }),
    )
}

/// The problems of one entry generating below `internal/generated` of the tree of `files`.
fn problems_of(files: &[(&str, &str)]) -> Vec<CliProblem> {
    let (_guard, root) = write_tree(files);
    let entry = ConfiguredTargetEntry {
        settings: entry_of(json!({ "id": "server", "use": "echo", "api": "tasks" })),
        root: root.join(Utf8PathBuf::from("internal/generated")),
    };
    let targets = [EntryTarget {
        entry: &entry,
        target: echo_target(),
    }];

    check_app_compatibility(
        &targets,
        None,
        MatrixCheckLevel::default(),
        &CompatibilityMatrix::parse().expect("the matrix"),
    )
    .expect("an outcome")
    .problems
}

/// A `go.mod` that requires the adapter at `adapter` and the core at `core`.
fn module_requiring(adapter: &str, core: &str) -> String {
    format!("module a\nrequire (\n\t{ADAPTER} {adapter}\n\t{CORE} {core}\n)\n")
}

fn generator_version() -> &'static str {
    echo_target().metadata().version
}

fn go_get() -> String {
    let version = generator_version();

    format!("`go get {ADAPTER}@v{version} {CORE}@v{version}`")
}

fn only(problems: Vec<CliProblem>) -> CliProblem {
    let [problem] = <[CliProblem; 1]>::try_from(problems).expect("one problem");

    problem
}

#[test]
fn a_go_mod_that_requires_both_runtime_modules_at_the_generator_version_is_served() {
    let version = format!("v{}", generator_version());
    let module = module_requiring(&version, &version);

    assert_eq!(problems_of(&[("go.mod", &module)]), []);
}

#[test]
fn a_go_mod_that_does_not_require_the_runtime_is_refused_with_the_go_get_line() {
    let version = format!("v{}", generator_version());
    let without_adapter = format!("module a\nrequire {CORE} {version}\n");
    let without_core = format!("module a\nrequire {ADAPTER} {version}\n");

    for (module, missing) in [(without_adapter, ADAPTER), (without_core, CORE)] {
        let problem = only(problems_of(&[("go.mod", &module)]));

        assert_eq!(problem.code, "runtime.missing");
        assert!(
            problem.message.contains(&format!("`{missing}`")),
            "{}",
            problem.message
        );
        assert!(problem.fix.contains(&go_get()), "{}", problem.fix);
        assert_eq!(problem.location.as_deref(), Some("entry 'server'"));
    }
}

#[test]
fn a_go_mod_that_requires_another_version_of_either_module_is_refused() {
    let version = format!("v{}", generator_version());

    for (adapter, core, refused) in [
        ("v0.0.1", version.as_str(), ADAPTER),
        (version.as_str(), "v0.0.1", CORE),
    ] {
        let module = module_requiring(adapter, core);
        let problem = only(problems_of(&[("go.mod", &module)]));

        assert_eq!(problem.code, "runtime.version-mismatch");
        assert!(
            problem.message.contains(&format!("`{refused} 0.0.1`")),
            "{}",
            problem.message
        );
        assert!(problem.fix.contains(&go_get()), "{}", problem.fix);
    }
}

#[test]
fn a_replaced_directory_that_declares_no_version_is_refused_naming_it() {
    let version = format!("v{}", generator_version());
    let module = format!(
        "{}replace {ADAPTER} => ./adapter\n",
        module_requiring(&version, &version)
    );

    let problem = only(problems_of(&[("go.mod", &module)]));

    assert_eq!(problem.code, "config.matrix.version-unreadable");
    assert!(
        problem.message.contains("adapter/version.go"),
        "{}",
        problem.message
    );
}
