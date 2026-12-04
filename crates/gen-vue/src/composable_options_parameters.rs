//! The options parameters of the generated Vue composables, shared by the query library modules.

use seampact_plan::queries::QueryOperation;

/// A query composable's options: a value, a `ref` or a getter, required when the client method
/// requires a timeout.
#[must_use]
pub fn reactive_options_parameter(operation: &QueryOperation, type_text: &str) -> String {
    if operation.needs_timeout {
        format!("options: MaybeRefOrGetter<WithRequiredCall<{type_text}>>")
    } else {
        format!("options?: MaybeRefOrGetter<{type_text} | undefined>")
    }
}

/// A mutation composable's options, required when the client method requires a timeout.
#[must_use]
pub fn mutation_options_parameter(operation: &QueryOperation, type_text: &str) -> String {
    if operation.needs_timeout {
        format!("options: WithRequiredCall<{type_text}>")
    } else {
        format!("options?: {type_text}")
    }
}
