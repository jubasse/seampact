//! The bucket a throttle rule counts a request in: where each value of its key comes from, and the lines that build it
//! before the rule is asked.

use seampact_family_rust::{RustWriter, string_literal};
use seampact_ir::Bucket;

/// The variable of the bucket, named after the field of the question that takes it.
pub(super) const BUCKET_FIELD: &str = "bucket";
/// The JSON of the caller, which the check of the principal gives.
const CHECKED_PRINCIPAL: &str = "checked_principal";
/// The same where a guest may call, null for a guest.
const COUNTED_CALLER: &str = "counted_caller";

/// One value of the key of a bucket.
pub(super) enum CountedValue<'run> {
    /// A path parameter, with the function that checks it.
    Path { name: &'run str, reader: String },
    /// The id of a scope resolved before, by the path parameter that holds it.
    ScopeId { parameter: &'run str },
    /// A member of the principal; a member the caller has no value for counts as null.
    Principal { member: &'run str },
    /// A member of the principal where a guest may call, who counts as null.
    PrincipalOrGuest { member: &'run str },
}

impl CountedValue<'_> {
    fn is_of_the_principal(&self) -> bool {
        matches!(self, Self::Principal { .. } | Self::PrincipalOrGuest { .. })
    }

    /// The JSON of the value.
    fn expression(&self) -> String {
        let (object, member) = match self {
            Self::Path { name, .. } => ("request.path()", name),
            Self::ScopeId { parameter } => ("request.path()", parameter),
            Self::Principal { member } => (CHECKED_PRINCIPAL, member),
            Self::PrincipalOrGuest { member } => (COUNTED_CALLER, member),
        };

        format!("{object}[{}].clone()", string_literal(member))
    }
}

/// The bucket of one rule an operation asks.
pub(super) struct AskedBucket<'run> {
    pub(super) api: &'run str,
    pub(super) declared: &'run Bucket,
    /// The values of its key, in their declared order.
    pub(super) counted: Vec<CountedValue<'run>>,
}

impl AskedBucket<'_> {
    pub(super) fn counts_the_principal(&self) -> bool {
        self.counted.iter().any(CountedValue::is_of_the_principal)
    }

    /// Writes the variable that holds the bucket. A path parameter is checked first, as before any hook that sees it.
    pub(super) fn write(&self, steps: &mut RustWriter) {
        for value in &self.counted {
            if let CountedValue::Path { reader, .. } = value {
                steps.line(&format!("{reader}(&request)?;"));
            }
        }

        if self
            .counted
            .iter()
            .any(|value| matches!(value, CountedValue::PrincipalOrGuest { .. }))
        {
            steps.line(&format!("let {COUNTED_CALLER} = {CHECKED_PRINCIPAL}"));
            steps.indented(|chain| {
                chain.line(".as_ref()");
                chain.line(".unwrap_or(&::serde_json::Value::Null);");
            });
        }

        let id = string_literal(self.declared.id.as_str());
        let values: Vec<String> = self.counted.iter().map(CountedValue::expression).collect();
        let limit = optional(self.declared.limit.map(|limit| limit.to_string()));
        let window = optional(
            self.declared
                .window_ms
                .map(|window_ms| format!("Duration::from_millis({window_ms})")),
        );

        steps.call_after("let counted =", "vec![", &values, "];");
        steps.line(&format!("let {BUCKET_FIELD} = ThrottleBucket {{"));
        steps.indented(|fields| {
            fields.struct_field("id", &id);
            fields.struct_field(
                "key",
                &format!("throttle_key({}, {id}, counted)", string_literal(self.api)),
            );
            fields.struct_field("limit", &limit);
            fields.struct_field("window", &window);
        });
        steps.line("};");
    }
}

fn optional(value: Option<String>) -> String {
    value.map_or_else(|| "None".to_owned(), |value| format!("Some({value})"))
}
