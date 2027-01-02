//! The forms of `go.mod` and `go.work` the CLI reads, one sentence each.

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
