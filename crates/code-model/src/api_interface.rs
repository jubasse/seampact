//! An interface generated per api over a runtime one (ADR 0025 "The runtime packages"): the
//! class the container, a listener or the autoconfiguration matches by type, so two apis sharing
//! one runtime never share one binding (`ApiInterfaceFile.php`).

use crate::api_declarations::declaration_parts::{doc_lines, interface_declaration};
use crate::class_file::PhpClassFile;
use crate::language_rules::LanguageRules;
use crate::tree::{Declaration, TypeUse};

/// The interface `class_name` extending the runtime interface `runtime_interface`, with the doc
/// `comment`, and the file that claimed its names, for the target to add its own.
#[must_use]
pub fn api_interface_declaration(
    rules: &LanguageRules,
    class_name: &str,
    runtime_interface: &str,
    comment: &str,
) -> (PhpClassFile, Declaration) {
    let mut file = PhpClassFile::new(rules, class_name);
    let mut declaration = interface_declaration(file.short_name(), doc_lines(comment));

    declaration.extends = vec![TypeUse::named(&file.type_name(runtime_interface))];

    (file, declaration)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PHP;

    #[test]
    fn the_interface_extends_the_runtime_one_through_an_import() {
        let (file, declaration) = api_interface_declaration(
            &PHP,
            "App\\Api\\TasksUnexpectedErrorListener",
            "Seampact\\Hooks\\UnexpectedErrorListener",
            "The api's listener.",
        );

        assert_eq!(declaration.name, "TasksUnexpectedErrorListener");
        assert_eq!(
            declaration.extends,
            vec![TypeUse::named("UnexpectedErrorListener")]
        );
        assert_eq!(declaration.doc, vec!["The api's listener.".to_owned()]);
        assert_eq!(file.imports().len(), 1);
    }
}
