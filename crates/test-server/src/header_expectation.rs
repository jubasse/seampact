//! The check of one response header.

use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{array_at, object_at, string_at};

use crate::member_checks::{is_lowercase_header_name, refusal, strings_at};

const HEADER_EXPECTATION_MEMBERS: [&str; 4] = ["equals", "contains", "excludes", "absent"];

/// What one response header must show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderExpectation {
    /// The whole value.
    Equals(String),
    /// Each of these texts in the value.
    Contains(Vec<String>),
    /// The value without this text; an absent header passes.
    Excludes(String),
    /// No such header.
    Absent,
}

/// The header checks of an expectation, by lowercase name in the order written.
pub(crate) fn read_header_expectations(
    value: &JsonValue,
    pointer: &str,
) -> Result<Vec<(String, HeaderExpectation)>, JsonReadError> {
    object_at(Some(value), pointer, None)?
        .iter()
        .map(|(name, expectation)| {
            let header_pointer = format!("{pointer}/{name}");

            if !is_lowercase_header_name(name) {
                return Err(refusal(&header_pointer, "header names are lowercase"));
            }

            let expectation = read_one(expectation, &header_pointer)?;

            Ok((name.clone(), expectation))
        })
        .collect()
}

fn read_one(value: &JsonValue, pointer: &str) -> Result<HeaderExpectation, JsonReadError> {
    let checks = object_at(Some(value), pointer, Some(&HEADER_EXPECTATION_MEMBERS))?;
    let mut written = checks.iter();
    let (Some((check, operand)), None) = (written.next(), written.next()) else {
        return Err(refusal(
            pointer,
            "a header expectation holds one of `equals`, `contains`, `excludes`, `absent`",
        ));
    };
    let operand_pointer = format!("{pointer}/{check}");

    match check.as_str() {
        "equals" => string_at(Some(operand), &operand_pointer)
            .map(|text| HeaderExpectation::Equals(text.to_owned())),
        "excludes" => string_at(Some(operand), &operand_pointer)
            .map(|text| HeaderExpectation::Excludes(text.to_owned())),
        "contains" => {
            if array_at(Some(operand), &operand_pointer)?.is_empty() {
                return Err(refusal(
                    &operand_pointer,
                    "`contains` lists at least one text",
                ));
            }

            strings_at(Some(operand), &operand_pointer).map(HeaderExpectation::Contains)
        }
        _ if operand == &JsonValue::Bool(true) => Ok(HeaderExpectation::Absent),
        _ => Err(refusal(&operand_pointer, "`absent` is `true`")),
    }
}
