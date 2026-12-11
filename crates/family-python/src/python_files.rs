//! The files a Python target writes: a printed module and a package's own module.

use seampact_code_model::{Item, PYTHON, SourceFile, print_source_file};
use seampact_target::GeneratedFile;

/// The module `file` printed under the Python rules, written at `path`.
#[must_use]
pub fn printed_module(path: &str, file: &SourceFile) -> GeneratedFile {
    GeneratedFile {
        path: path.to_owned(),
        contents: print_source_file(file, &PYTHON),
    }
}

/// The package's `__init__.py`: its docstring alone, naming the api and the target.
#[must_use]
pub fn package_module(api: &str, target_title: &str) -> SourceFile {
    SourceFile {
        namespace: None,
        doc: vec![format!(
            "The generated code of api '{api}' for the {target_title} target."
        )],
        import_groups: Vec::new(),
        items: Vec::<Item>::new(),
    }
}
