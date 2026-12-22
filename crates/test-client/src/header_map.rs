use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::string_map_at;

use crate::member_fault::member_fault;

/// Refuses a header name a case does not write in lower case, the form the checks compare.
pub(crate) fn check_header_name(name: &str, pointer: &str) -> Result<(), JsonReadError> {
    let is_lowercase_name = !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');

    if is_lowercase_name {
        return Ok(());
    }

    Err(member_fault(
        &format!("{pointer}/{name}"),
        "header names are lowercase",
    ))
}

/// The headers at `pointer`, names in lower case, each with a string value.
pub(crate) fn header_map_at(
    value: Option<&JsonValue>,
    pointer: &str,
) -> Result<Vec<(String, String)>, JsonReadError> {
    let headers = string_map_at(value, pointer)?;

    for (name, _) in &headers {
        check_header_name(name, pointer)?;
    }

    Ok(headers)
}
