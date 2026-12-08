//! The names of a resource and of a processor (`ApiPlatformPlacement.php`): the resource is named
//! after its endpoints interface, the processor after the operation's input, and the resource's
//! short name is the item schema its success responses name, else the resource's own name.

use seampact_code_model::{PHP, short_name_of};
use seampact_ir::{Operation, TypeUse};

const ENDPOINTS_SUFFIX: &str = "Endpoints";
const INPUT_SUFFIX: &str = "Input";
const SUCCESS_STATUSES: std::ops::Range<i64> = 200..300;

/// The name of the resource of the endpoints interface `endpoints`: its short name without
/// `Endpoints`.
pub(crate) fn resource_group_name(endpoints: &str) -> String {
    without_suffix(short_name_of(&PHP, endpoints), ENDPOINTS_SUFFIX)
}

/// The name of the processor of an operation whose input class is `input_class`: its short name
/// without `Input`.
pub(crate) fn processor_name(input_class: &str) -> String {
    without_suffix(short_name_of(&PHP, input_class), INPUT_SUFFIX)
}

/// The API Platform short name of the resource of `endpoints` that serves `operations`: the
/// schema the body of the first success response names, else the resource's own name.
pub(crate) fn resource_short_name(endpoints: &str, operations: &[&Operation]) -> String {
    operations
        .iter()
        .flat_map(|operation| &operation.responses)
        .filter(|response| SUCCESS_STATUSES.contains(&response.status))
        .find_map(|response| match &response.body {
            Some(TypeUse::Ref(reference)) => Some(reference.schema.to_string()),
            _ => None,
        })
        .unwrap_or_else(|| resource_group_name(endpoints))
}

fn without_suffix(name: &str, suffix: &str) -> String {
    name.strip_suffix(suffix).unwrap_or(name).to_owned()
}
