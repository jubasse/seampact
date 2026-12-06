//! Which values of a generated class are sensitive and redacted when it is dumped
//! (`RedactedMembers.php`); the class that holds them prints its redaction through the code
//! model.

use seampact_ir::TypeUse;

/// What a dump of a sensitive value shows instead of the value.
pub const REDACTED: &str = "[redacted]";

/// Whether a value of `type_use` is sensitive: a sensitive scalar, or a list of them.
#[must_use]
pub fn is_sensitive(type_use: &TypeUse) -> bool {
    match type_use {
        TypeUse::Scalar(scalar) => scalar.sensitive == Some(true),
        TypeUse::Array(array) => is_sensitive(&array.items),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn type_use_of(document: Value) -> Result<TypeUse, serde_json::Error> {
        serde_json::from_value(document)
    }

    fn scalar(sensitive: Option<bool>) -> Value {
        let mut scalar = json!({
            "kind": "scalar",
            "type": "string",
            "refinements": {},
            "normalized": "string",
        });

        if let Some(flag) = sensitive {
            scalar["sensitive"] = json!(flag);
        }

        scalar
    }

    #[test]
    fn a_scalar_is_sensitive_only_when_marked() -> Result<(), serde_json::Error> {
        assert!(is_sensitive(&type_use_of(scalar(Some(true)))?));
        assert!(!is_sensitive(&type_use_of(scalar(Some(false)))?));
        assert!(!is_sensitive(&type_use_of(scalar(None))?));

        Ok(())
    }

    #[test]
    fn a_list_of_sensitive_values_is_sensitive_at_any_depth() -> Result<(), serde_json::Error> {
        let list = |items: Value| json!({ "kind": "array", "items": items, "normalized": "list" });

        assert!(is_sensitive(&type_use_of(list(scalar(Some(true))))?));
        assert!(is_sensitive(&type_use_of(list(list(scalar(Some(true)))))?));
        assert!(!is_sensitive(&type_use_of(list(scalar(None)))?));

        Ok(())
    }

    #[test]
    fn a_type_that_is_neither_a_scalar_nor_a_list_is_not_sensitive() -> Result<(), serde_json::Error>
    {
        let reference = json!({ "kind": "ref", "schema": "task", "normalized": "task" });

        assert!(!is_sensitive(&type_use_of(reference)?));

        Ok(())
    }
}
