//! The generated module the yup validators share: the unknown keys check of input objects, the
//! multiple-of check, and the Standard Schema that validates an operation's request and names
//! each issue by its contract rule, the convention a server boundary renders (`code: "custom"`
//! with `params.rule`).

/// The module path of the shared support, without extension.
pub const YUP_SUPPORT_MODULE: &str = "yup-support";

/// The export that refuses the keys an input object does not declare.
pub const UNKNOWN_KEYS_TEST: &str = "unknownKeysTest";

/// The export that wraps a yup schema as a Standard Schema.
pub const STANDARD_SCHEMA_OF: &str = "standardSchemaOf";

/// The source of the support module. yup writes an error path as `a.b[0]["c.d"]`: a name with a
/// dot is bracketed, an index is `[n]`. The generator refuses a name with `"`, `[` or `]`, which
/// would make the path ambiguous, so the split in it is exact.
pub const YUP_SUPPORT_SOURCE: &str = include_str!("yup_support_module.txt");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_support_source_declares_the_two_exports_the_modules_import() {
        assert!(YUP_SUPPORT_SOURCE.contains(&format!("export const {UNKNOWN_KEYS_TEST}:")));
        assert!(YUP_SUPPORT_SOURCE.contains(&format!("export function {STANDARD_SCHEMA_OF}(")));
    }
}
