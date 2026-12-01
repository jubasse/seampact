//! The `InputRules` type of the routes module (ADR 0028 section 4, Per family): for each
//! operation and part with input, the library schema type of the api's validators over that part
//! as its handler receives it, without the body proof fields. The registration's `inputRules`
//! takes it, so a misspelt operation, a wrong part, a missing member or another library's schema
//! does not compile. class-validator registers a class, checked on its members only.

use seampact_family_typescript::{module_specifier_literal, string_literal};
use seampact_ir::{ContractIr, Operation};
use seampact_target::{ImportSpecifierStyle, LinkStyle, TargetFailure, relative_module_specifier};

use crate::server_types::{HANDLERS_MODULE, operation_identifier};

const INPUT_RULES_EXPORT: &str = "InputRules";
const HANDLER_INPUTS_EXPORT: &str = "HandlerInputs";
const CLASS_RULE_EXPORT: &str = "InputRuleClass";
const SCHEMA_RULE_EXPORT: &str = "InputRuleSchema";

/// The type's imports and declaration in the routes module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputRulesTypeSource {
    /// The import lines.
    pub imports: Vec<String>,
    /// The declaration's lines.
    pub declaration: Vec<String>,
}

/// A part of an operation's input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputPart {
    Path,
    Query,
    Headers,
    Body,
}

impl InputPart {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Query => "query",
            Self::Headers => "headers",
            Self::Body => "body",
        }
    }
}

/// The type in the routes module; `validator_of` gives the expression of an operation's input
/// validator.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive.
pub fn input_rules_type_source(
    ir: &ContractIr,
    runtime_package: &str,
    style: LinkStyle,
    from_file: &str,
    import_style: ImportSpecifierStyle,
    validator_of: impl Fn(&Operation) -> Option<String>,
) -> Result<InputRulesTypeSource, TargetFailure> {
    let is_class_style = style == LinkStyle::ClassValidator;
    let rule_type = |validator: &str, part: &str| {
        if is_class_style {
            format!("{CLASS_RULE_EXPORT}<{part}>")
        } else {
            format!("{SCHEMA_RULE_EXPORT}<typeof {validator}, {part}>")
        }
    };
    let mut members: Vec<String> = Vec::new();

    for operation in &ir.operations {
        let parts = parts_with_input(operation);
        let Some(validator) = validator_of(operation) else {
            continue;
        };

        if parts.is_empty() {
            continue;
        }

        let handler_input = format!(
            "{HANDLER_INPUTS_EXPORT}[{}]",
            string_literal(&operation_identifier(operation)?)
        );

        members.push(format!(
            "  readonly {}?: {{",
            string_literal(operation.id.as_str())
        ));

        for part in parts {
            members.push(format!(
                "    readonly {}?: {};",
                part.as_str(),
                rule_type(&validator, &part_type(operation, &handler_input, part))
            ));
        }

        members.push("  };".to_owned());
    }

    let rule_export = if is_class_style {
        CLASS_RULE_EXPORT
    } else {
        SCHEMA_RULE_EXPORT
    };
    let handlers_specifier = relative_module_specifier(from_file, HANDLERS_MODULE, import_style);

    Ok(InputRulesTypeSource {
        imports: vec![
            format!(
                "import type {{ {rule_export} }} from {};",
                module_specifier_literal(runtime_package)
            ),
            format!(
                "import type {{ {HANDLER_INPUTS_EXPORT} }} from {};",
                module_specifier_literal(&handlers_specifier)
            ),
        ],
        declaration: vec![
            "/** The app's own rules on each operation's input parts, in the library of the api's validators (step 8b). */".to_owned(),
            format!(
                "export type {INPUT_RULES_EXPORT} = {{\n{}\n}};",
                members.join("\n")
            ),
        ],
    })
}

fn parts_with_input(operation: &Operation) -> Vec<InputPart> {
    let present = [
        (InputPart::Path, !operation.params.path.is_empty()),
        (InputPart::Query, !operation.params.query.is_empty()),
        (InputPart::Headers, !operation.params.header.is_empty()),
        (InputPart::Body, operation.input.is_some()),
    ];

    present
        .into_iter()
        .filter_map(|(part, is_present)| is_present.then_some(part))
        .collect()
}

fn part_type(operation: &Operation, handler_input: &str, part: InputPart) -> String {
    let part_text = format!("{handler_input}[{}]", string_literal(part.as_str()));
    let proofs = match (part, &operation.input) {
        (InputPart::Body, Some(input)) => input.proofs.as_deref().unwrap_or_default(),
        _ => &[],
    };

    if proofs.is_empty() {
        return part_text;
    }

    let names: Vec<String> = proofs
        .iter()
        .map(|proof| string_literal(&proof.name))
        .collect();

    format!("Omit<{part_text}, {}>", names.join(" | "))
}
