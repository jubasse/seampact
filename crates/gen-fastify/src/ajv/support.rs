//! The generated module the Ajv validators share: the one boundary-owned Ajv instance, and the
//! Standard Schema that validates without conversion, keeps the declared keys only and names each
//! issue by its contract rule, the convention a server boundary renders (`code: "custom"` with
//! `params.rule`, `unrecognized_keys` with `keys`).

use seampact_family_validators::{
    IS_DATE_TIME, IS_INTEGER_MULTIPLE, UUID_LAYOUT, WIRE_CHECKS_MODULE,
};

/// The module name of the support source, under the validators directory.
pub const AJV_SUPPORT_MODULE: &str = "ajv-support";

/// The keyword the module registers beside Ajv's own: the plan's messages.
pub const MESSAGES_KEYWORD: &str = "seampactMessages";

/// The keyword the module registers for the exact multiple of an integer.
pub const INTEGER_MULTIPLE_KEYWORD: &str = "seampactIntegerMultipleOf";

/// The support module's export that wraps a rendered schema.
pub const AJV_STANDARD_SCHEMA: &str = "ajvStandardSchema";

/// The support source with its fixed names written in. The Ajv instance is the boundary's: the
/// app's Fastify options (coercion, removal of extra keys, defaults) never reach it. Formats come
/// from the generated checks, never from a library of formats; lengths count code points (Ajv's
/// own count); `ownProperties` ignores inherited members.
const AJV_SUPPORT_TEMPLATE: &str = include_str!("ajv_support.ts.in");

/// The support source of the Ajv validators.
#[must_use]
pub fn ajv_support_source() -> String {
    [
        ("{{IS_DATE_TIME}}", IS_DATE_TIME),
        ("{{IS_INTEGER_MULTIPLE}}", IS_INTEGER_MULTIPLE),
        ("{{WIRE_CHECKS_MODULE}}", WIRE_CHECKS_MODULE),
        ("{{UUID_LAYOUT}}", UUID_LAYOUT),
        ("{{INTEGER_MULTIPLE_KEYWORD}}", INTEGER_MULTIPLE_KEYWORD),
        ("{{MESSAGES_KEYWORD}}", MESSAGES_KEYWORD),
        ("{{AJV_STANDARD_SCHEMA}}", AJV_STANDARD_SCHEMA),
    ]
    .into_iter()
    .fold(AJV_SUPPORT_TEMPLATE.to_owned(), |source, (name, value)| {
        source.replace(name, value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_placeholder_of_the_template_is_filled() {
        assert!(!ajv_support_source().contains("{{"));
    }

    #[test]
    fn the_source_names_the_keywords_and_the_export_it_registers() {
        let source = ajv_support_source();

        assert!(source.contains("export function ajvStandardSchema(schema: SchemaObject)"));
        assert!(source.contains(r#"keyword: "seampactMessages""#));
        assert!(source.contains(r#"["seampactIntegerMultipleOf", "multipleOf"]"#));
        assert!(
            source.contains(r#"import { isDateTime, isIntegerMultiple } from "./wire-checks.js";"#)
        );
    }
}
