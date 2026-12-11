//! The imports of a Python module, sorted and grouped in ruff's sections.

use std::collections::BTreeMap;

use super::stdlib_modules::is_standard_library_module;
use crate::tree::{Import, ImportKind};

/// A module written `.name` is a sibling module of the api's package.
const SIBLING_PREFIX: &str = ".";

/// The first-party package of the generated code.
const FIRST_PARTY_PACKAGE: &str = "seampact";

/// The module of an api's package that holds its operation types.
const OPERATIONS_MODULE: &str = "operations";

/// The section of a module: the standard library, third party, `seampact`, then the api's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ImportSection {
    StandardLibrary,
    ThirdParty,
    FirstParty,
    Sibling,
}

/// `imports` sorted by module and split into ruff's sections, an empty section left out.
///
/// A module imported twice keeps its last alias.
#[must_use]
pub fn python_import_groups(imports: &[Import]) -> Vec<Vec<Import>> {
    let mut by_module: BTreeMap<&str, &Import> = BTreeMap::new();

    for import in imports {
        by_module.insert(&import.path, import);
    }

    let mut sections: BTreeMap<ImportSection, Vec<Import>> = BTreeMap::new();

    for (module, import) in by_module {
        sections
            .entry(section_of(module))
            .or_default()
            .push(import.clone());
    }

    // Ruff writes `from . import <module>` lines before the `from .operations import` one.
    if let Some(siblings) = sections.get_mut(&ImportSection::Sibling) {
        siblings.sort_by_key(|import| import.kind == ImportKind::Member);
    }

    sections.into_values().collect()
}

/// The package-relative imports of a module, which ruff sorts after the others: one
/// `from . import <module> as _<module>` per sibling module, then the `names` of the
/// package's operations module in ruff's order (constants, classes, the rest).
#[must_use]
pub fn python_local_imports(modules: &[&str], names: &[&str]) -> Vec<Import> {
    let mut sorted_modules: Vec<&str> = modules.to_vec();

    sorted_modules.sort_unstable();

    let mut imports: Vec<Import> = sorted_modules
        .iter()
        .map(|module| Import {
            path: format!("{SIBLING_PREFIX}{module}"),
            alias: Some(format!("_{module}")),
            kind: ImportKind::Class,
        })
        .collect();
    let mut ordered: Vec<&str> = names.to_vec();

    ordered.sort_unstable_by_key(|name| (member_rank(name), *name));
    ordered.dedup();

    imports.extend(ordered.iter().map(|name| Import {
        path: format!("{SIBLING_PREFIX}{OPERATIONS_MODULE}.{name}"),
        alias: None,
        kind: ImportKind::Member,
    }));

    imports
}

fn section_of(module: &str) -> ImportSection {
    if module.starts_with(SIBLING_PREFIX) {
        return ImportSection::Sibling;
    }

    let top = module.split('.').next().unwrap_or(module);

    if top == FIRST_PARTY_PACKAGE {
        ImportSection::FirstParty
    } else if is_standard_library_module(top) {
        ImportSection::StandardLibrary
    } else {
        ImportSection::ThirdParty
    }
}

// ruff's `order-by-type`: constants, then classes, then the rest.
fn member_rank(name: &str) -> u8 {
    let has_upper = name.chars().any(char::is_uppercase);
    let has_lower = name.chars().any(char::is_lowercase);

    if has_upper && !has_lower {
        0
    } else if name.chars().next().is_some_and(char::is_uppercase) {
        1
    } else {
        2
    }
}
