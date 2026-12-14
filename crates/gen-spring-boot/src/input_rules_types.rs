//! The app input rules of one api (ADR 0028 section 4): one interface per operation with input,
//! typed over the operation's input record, which the app implements as a bean.

use seampact_code_model::{DeclarationKind, JAVA, TypeUse, doc_lines, short_name_of};

use crate::java_declarations::public_declaration;
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::spring_layout::{SpringLayout, runtime_class};

const RUNTIME_INPUT_RULES: &str = "InputRules";

/// Whether the target writes the input rule interfaces: the transitional `inputRules` option, off
/// until the TypeScript oracle is retired and the rules are always written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputRulesMode {
    /// No interface is written, and the binding names none.
    #[default]
    Off,
    /// One interface per operation with input.
    On,
}

/// The input rules interface of each operation with input: the app's bean implements it, and the
/// boundary calls it at step 8b.
#[must_use]
pub fn input_rules_types(layout: &SpringLayout<'_>) -> Vec<GeneratedType> {
    layout
        .input_rules_classes()
        .filter_map(|(operation_id, rules_class)| {
            let input_class = &layout.operation(operation_id)?.input;

            Some(input_rules_type(
                layout,
                operation_id,
                rules_class,
                input_class,
            ))
        })
        .collect()
}

fn input_rules_type(
    layout: &SpringLayout<'_>,
    operation_id: &str,
    rules_class: &str,
    input_class: &str,
) -> GeneratedType {
    let mut names = JavaFileNames::new(layout, rules_class);
    let runtime = names.name(&runtime_class(RUNTIME_INPUT_RULES));
    let input = names.name(input_class);
    let mut declaration = public_declaration(
        DeclarationKind::Interface,
        short_name_of(&JAVA, rules_class),
    );

    declaration.doc = doc_lines(&format!(
        "The input rules of the operation '{operation_id}': register one bean implementing it, and refuse with `rejectValue` on a member of the input record."
    ));
    declaration.extends = vec![TypeUse::Named {
        name: runtime,
        arguments: vec![TypeUse::named(&input)],
    }];

    names.finish(declaration)
}
