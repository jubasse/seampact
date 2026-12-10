//! The import sections and the package-relative imports of a Python module, as the 1.x
//! `PythonModule` and `with_local_imports` write them.

use seampact_code_model::{
    Declaration, DeclarationKind, Import, ImportKind, Item, PYTHON, SourceFile, print_source_file,
    python_import_groups, python_local_imports,
};

fn module_import(path: &str, alias: &str) -> Import {
    Import {
        path: path.to_owned(),
        alias: Some(alias.to_owned()),
        kind: ImportKind::Class,
    }
}

fn empty_class() -> Item {
    Item::Declaration(Declaration {
        kind: DeclarationKind::Class,
        name: "A".to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        extends: Vec::new(),
        implements: Vec::new(),
        permits: Vec::new(),
        members: Vec::new(),
    })
}

#[test]
fn a_module_sorts_its_imports_in_ruffs_four_sections() {
    let imports: Vec<Import> = [
        ("typing", "_typing"),
        ("pydantic", "_pydantic"),
        ("seampact.hooks", "_hooks"),
        ("collections.abc", "_abc"),
        ("dataclasses", "_dataclasses"),
        (".schemas", "_schemas"),
        ("datetime", "_datetime"),
        ("seampact.codegen.runtime.contract", "_contract"),
    ]
    .map(|(path, alias)| module_import(path, alias))
    .to_vec();
    let file = SourceFile {
        doc: vec!["Doc.".to_owned()],
        import_groups: python_import_groups(&imports),
        items: vec![empty_class()],
        ..SourceFile::default()
    };

    assert_eq!(
        print_source_file(&file, &PYTHON),
        "\"\"\"Doc.\"\"\"\n\n\
         import collections.abc as _abc\n\
         import dataclasses as _dataclasses\n\
         import datetime as _datetime\n\
         import typing as _typing\n\n\
         import pydantic as _pydantic\n\n\
         import seampact.codegen.runtime.contract as _contract\n\
         import seampact.hooks as _hooks\n\n\
         from . import schemas as _schemas\n\n\n\
         class A:\n    pass\n"
    );
}

#[test]
fn local_imports_sort_modules_then_names_as_constants_classes_and_the_rest() {
    let file = SourceFile {
        import_groups: vec![python_local_imports(
            &["schemas", "routes"],
            &["Task", "TASKS", "make_it", "Other", "Task"],
        )],
        items: vec![empty_class()],
        ..SourceFile::default()
    };

    assert_eq!(
        print_source_file(&file, &PYTHON),
        "from . import routes as _routes\n\
         from . import schemas as _schemas\n\
         from .operations import TASKS, Other, Task, make_it\n\n\n\
         class A:\n    pass\n"
    );
}

#[test]
fn local_names_past_the_width_go_one_per_line_in_parentheses() {
    let names: Vec<String> = (0..4)
        .map(|index| format!("Name{}{index}", "N".repeat(40)))
        .collect();
    let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
    let file = SourceFile {
        import_groups: vec![python_local_imports(&["schemas"], &borrowed)],
        ..SourceFile::default()
    };
    let listed: Vec<String> = names.iter().map(|name| format!("    {name},\n")).collect();
    let listed = listed.concat();

    assert_eq!(
        print_source_file(&file, &PYTHON),
        format!("from . import schemas as _schemas\nfrom .operations import (\n{listed})\n")
    );
}
