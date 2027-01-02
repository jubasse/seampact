//! The forms of `go.mod` and `go.work` the CLI reads, one sentence each.

#![allow(
    clippy::expect_used,
    reason = "test code: a failed lookup is the failed test"
)]

mod support;

use seampact_cli_config::GoModule;
use support::write_tree;

#[test]
fn the_module_line_names_the_module_that_covers_a_directory_below_it() {
    let (_guard, root) = write_tree(&[("go.mod", "module example.com/app\n\ngo 1.27\n")]);

    let module = GoModule::covering(&root.join("internal/generated"))
        .expect("a readable tree")
        .expect("a module");

    assert_eq!(module.path(), "example.com/app");
    assert_eq!(module.directory(), root);
}

const CORE: &str = "github.com/jubasse/seampact/go/seampact";

/// The version the module of `files`, whose `go.mod` is at the root, builds the core at.
fn core_version_of(files: &[(&str, &str)]) -> Option<String> {
    let (_guard, root) = write_tree(files);

    GoModule::covering(&root)
        .expect("a readable tree")
        .expect("a module")
        .version_of(CORE)
        .expect("a readable version")
}

#[test]
fn a_require_line_gives_the_version_of_its_module() {
    let module = format!("module a\nrequire {CORE} v0.1.2\n");

    assert_eq!(
        core_version_of(&[("go.mod", &module)]),
        Some("0.1.2".to_owned())
    );
}

#[test]
fn a_require_block_gives_the_versions_of_its_modules() {
    let module = format!(
        "module a\r\nrequire (\r\n\tgithub.com/labstack/echo/v5 v5.4.7\r\n\t{CORE} v0.1.2 // indirect\r\n)\r\n"
    );

    assert_eq!(
        core_version_of(&[("go.mod", &module)]),
        Some("0.1.2".to_owned())
    );
}

#[test]
fn a_block_is_read_without_a_space_before_its_parenthesis() {
    let module = format!(
        "module(\n\ta\n)\nrequire(\n\t{CORE} v0.1.2\n)\nreplace(\n\t{CORE} => example.com/fork v0.1.3\n)\n"
    );
    let empty = format!("module a\nrequire ()\nreplace()\nrequire {CORE} v0.1.2\n");

    assert_eq!(
        core_version_of(&[("go.mod", &module)]),
        Some("0.1.3".to_owned())
    );
    assert_eq!(
        core_version_of(&[("go.mod", &empty)]),
        Some("0.1.2".to_owned())
    );
}

#[test]
fn a_comment_requires_nothing_and_a_quoted_path_is_read_without_its_quotes() {
    let commented = format!("module a\n// require {CORE} v0.1.2\n/// {CORE} /* v0.1.2\n");
    let quoted = format!(
        "module \"a\" // the app\nrequire (// its runtime\n\t\"{CORE}\" v0.1.2//pinned\n)\n"
    );

    assert_eq!(core_version_of(&[("go.mod", &commented)]), None);
    assert_eq!(
        core_version_of(&[("go.mod", &quoted)]),
        Some("0.1.2".to_owned())
    );
}

#[test]
fn a_go_mod_that_cannot_be_read_as_one_is_refused_naming_it() {
    for (text, reason) in [
        ("go 1.27\n", "`module`"),
        ("module a\nrequire (\n", "not closed"),
        ("module a\nrequire \"b v1\n", "quoted"),
        ("module a\nrequire example.com/b\n", "`require`"),
        ("module a\n/* the app */\n", "`/*`"),
        (
            "module a\nrequire example.com/b v1.0.0/* pinned */\n",
            "`/*`",
        ),
        ("module a\nmodule b\n", "two `module`"),
        ("module (\n\ta\n\tb\n)\n", "two `module`"),
        ("module a\nignore\n", "`ignore`"),
    ] {
        let (_guard, root) = write_tree(&[("go.mod", text)]);

        let refused = GoModule::covering(&root).expect_err(text);

        assert_eq!(refused.file, root.join("go.mod"), "{text:?}");
        assert!(refused.reason.contains(reason), "{text:?}: {refused}");
    }
}

/// A `version.go` of the runtime that declares `version`.
fn version_file(version: &str) -> String {
    format!(
        "package seampact\n\n// Version is the version of this module.\nconst Version = \"{version}\"\n"
    )
}

#[test]
fn a_replace_by_a_local_directory_gives_the_version_its_version_go_declares() {
    let module = format!("module a\nrequire {CORE} v0.1.0\nreplace {CORE} => ./third/core\n");
    let version = version_file("0.1.7");

    assert_eq!(
        core_version_of(&[("go.mod", &module), ("third/core/version.go", &version)]),
        Some("0.1.7".to_owned())
    );
}

#[test]
fn a_replace_by_another_module_gives_the_version_on_its_right() {
    let module = format!(
        "module a\nrequire {CORE} v0.1.0\nreplace (\n\t{CORE} => example.com/fork v0.3.0\n)\n"
    );

    assert_eq!(
        core_version_of(&[("go.mod", &module)]),
        Some("0.3.0".to_owned())
    );
}

#[test]
fn a_replace_of_one_version_applies_to_that_version_alone_and_wins() {
    let replaced = |required: &str| {
        format!(
            "module a\nrequire {CORE} {required}\nreplace {CORE} v0.1.0 => example.com/one v0.5.0\nreplace {CORE} => example.com/any v0.6.0\n"
        )
    };

    assert_eq!(
        core_version_of(&[("go.mod", &replaced("v0.1.0"))]),
        Some("0.5.0".to_owned())
    );
    assert_eq!(
        core_version_of(&[("go.mod", &replaced("v0.2.0"))]),
        Some("0.6.0".to_owned())
    );
}

#[test]
fn a_replace_of_a_module_that_is_not_required_adds_nothing() {
    let module = format!("module a\nreplace {CORE} => ./core\n");

    assert_eq!(core_version_of(&[("go.mod", &module)]), None);
}

#[test]
fn a_replaced_directory_without_a_version_to_read_is_refused_naming_its_file() {
    for files in [&[][..], &[("core/version.go", "package seampact\n")][..]] {
        let module = format!("module a\nrequire {CORE} v0.1.0\nreplace {CORE} => ./core\n");
        let mut files = files.to_vec();

        files.push(("go.mod", &module));

        let (_guard, root) = write_tree(&files);
        let refused = GoModule::covering(&root)
            .expect("a readable tree")
            .expect("a module")
            .version_of(CORE)
            .expect_err("no version");

        assert_eq!(refused.file, root.join("core/version.go"));
    }
}

const CORE_MODULE_FILE: &str = "module github.com/jubasse/seampact/go/seampact\n";

/// The version the module at `app` of the tree of `files` builds the core at.
fn app_core_version_of(files: &[(&str, &str)]) -> Option<String> {
    let (_guard, root) = write_tree(files);

    GoModule::covering(&root.join("app"))
        .expect("a readable tree")
        .expect("a module")
        .version_of(CORE)
        .expect("a readable version")
}

#[test]
fn a_go_work_that_uses_the_runtime_directory_gives_its_version_without_a_require() {
    let version = version_file("0.1.8");

    assert_eq!(
        app_core_version_of(&[
            ("go.work", "go 1.27\nuse (\n\t./app\n\t./core\n)\n"),
            ("app/go.mod", "module a\n"),
            ("core/go.mod", CORE_MODULE_FILE),
            ("core/version.go", &version),
        ]),
        Some("0.1.8".to_owned())
    );
}

#[test]
fn a_replace_of_a_go_work_wins_over_the_one_of_the_go_mod() {
    let module =
        format!("module a\nrequire {CORE} v0.1.0\nreplace {CORE} => example.com/mod v0.2.0\n");
    let workspace = format!("use ./app\nreplace {CORE} => example.com/work v0.3.0\n");

    assert_eq!(
        app_core_version_of(&[("go.work", &workspace), ("app/go.mod", &module)]),
        Some("0.3.0".to_owned())
    );
}

#[test]
fn a_go_work_that_does_not_use_the_module_says_nothing_of_it() {
    let module = format!("module a\nrequire {CORE} v0.1.0\n");
    let workspace = format!("use ./other\nreplace {CORE} => example.com/work v0.3.0\n");

    assert_eq!(
        app_core_version_of(&[("go.work", &workspace), ("app/go.mod", &module)]),
        Some("0.1.0".to_owned())
    );
}

#[test]
fn a_used_directory_without_a_go_mod_is_refused_naming_it() {
    let (_guard, root) = write_tree(&[
        ("go.work", "use ./app\nuse ./gone\n"),
        ("app/go.mod", "module a\n"),
    ]);

    let refused = GoModule::covering(&root.join("app"))
        .expect("a readable tree")
        .expect("a module")
        .version_of(CORE)
        .expect_err("a used directory that is gone");

    assert_eq!(refused.file, root.join("gone/go.mod"));
}

#[test]
fn the_nearest_go_mod_above_a_directory_gives_its_own_path() {
    let (_guard, root) = write_tree(&[
        ("go.mod", "module example.com/app\n"),
        ("services/tasks/go.mod", "module example.com/tasks\n"),
    ]);

    let module = GoModule::covering(&root.join("services/tasks/internal"))
        .expect("a readable tree")
        .expect("a module");

    assert_eq!(module.path(), "example.com/tasks");
    assert_eq!(module.directory(), root.join("services/tasks"));
}
