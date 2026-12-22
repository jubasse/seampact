//! Checks one received response against a step's expectation, each mismatch as a sentence.

use seampact_json::{JsonValue, json_at_pointer, stringify_json};

use crate::header_expectation::HeaderExpectation;
use crate::received_response::ReceivedResponse;
use crate::step_expectation::{BodyExpectation, StepExpectation};

/// Every mismatch of the status, headers and body; the log lines are checked apart.
#[must_use]
pub fn check_response(expectation: &StepExpectation, response: &ReceivedResponse) -> Vec<String> {
    let mut failures = Vec::new();

    if response.status != expectation.status {
        failures.push(format!(
            "status {}, expected {}; body: {}",
            response.status, expectation.status, response.text
        ));
    }

    for (name, header_expectation) in &expectation.headers {
        failures.extend(check_header(
            name,
            header_expectation,
            response.headers.get(name),
        ));
    }

    match &expectation.body {
        Some(BodyExpectation::Text(expected)) if response.text != *expected => {
            failures.push(format!(
                "body text {}, expected {}",
                quoted(&response.text),
                quoted(expected)
            ));
        }
        Some(BodyExpectation::Subset(expected)) => {
            failures.extend(check_body(expected, response));
        }
        Some(BodyExpectation::Text(_)) | None => {}
    }

    failures.extend(check_absent(&expectation.absent, response));

    failures
}

fn quoted(text: &str) -> String {
    stringify_json(&JsonValue::text(text))
}

fn not_json(response: &ReceivedResponse) -> String {
    format!("body is not JSON: {}", quoted(&response.text))
}

fn check_absent(pointers: &[String], response: &ReceivedResponse) -> Vec<String> {
    if pointers.is_empty() {
        return Vec::new();
    }

    let Some(json) = &response.json else {
        return vec![not_json(response)];
    };

    pointers
        .iter()
        .filter_map(|pointer| {
            let actual = json_at_pointer(json, pointer)?;

            Some(format!(
                "body member '{pointer}' is {}, expected absent",
                stringify_json(actual)
            ))
        })
        .collect()
}

fn check_header(name: &str, expectation: &HeaderExpectation, value: Option<&str>) -> Vec<String> {
    let absent_header = || vec![format!("header '{name}' is absent")];

    match (expectation, value) {
        (HeaderExpectation::Absent, Some(value)) => {
            vec![format!("header '{name}' is '{value}', expected absent")]
        }
        (HeaderExpectation::Excludes(part), Some(value)) if value.contains(part.as_str()) => {
            vec![format!(
                "header '{name}' is '{value}', expected without '{part}'"
            )]
        }
        (HeaderExpectation::Equals(_) | HeaderExpectation::Contains(_), None) => absent_header(),
        (HeaderExpectation::Equals(expected), Some(value)) if value != expected => {
            vec![format!(
                "header '{name}' is '{value}', expected '{expected}'"
            )]
        }
        (HeaderExpectation::Absent, None)
        | (HeaderExpectation::Excludes(_), _)
        | (HeaderExpectation::Equals(_), Some(_)) => Vec::new(),
        (HeaderExpectation::Contains(parts), Some(value)) => parts
            .iter()
            .filter(|part| !value.contains(part.as_str()))
            .map(|part| format!("header '{name}' is '{value}', expected to contain '{part}'"))
            .collect(),
    }
}

fn check_body(expected: &JsonValue, response: &ReceivedResponse) -> Vec<String> {
    let Some(actual) = &response.json else {
        return vec![not_json(response)];
    };

    subset_mismatches(expected, actual, "")
}

// Objects match member by member, arrays element by element with the same length, other values by
// equality.
fn subset_mismatches(expected: &JsonValue, actual: &JsonValue, pointer: &str) -> Vec<String> {
    match (expected, actual) {
        (JsonValue::Array(expected_items), JsonValue::Array(actual_items))
            if expected_items.len() == actual_items.len() =>
        {
            expected_items
                .iter()
                .zip(actual_items)
                .enumerate()
                .flat_map(|(index, (item, actual_item))| {
                    subset_mismatches(item, actual_item, &format!("{pointer}/{index}"))
                })
                .collect()
        }
        (JsonValue::Object(expected_members), JsonValue::Object(actual_members)) => {
            expected_members
                .iter()
                .flat_map(|(member, item)| {
                    let member_pointer = format!("{pointer}/{member}");

                    match actual_members.get(member) {
                        Some(actual_item) => subset_mismatches(item, actual_item, &member_pointer),
                        None => vec![format!(
                            "body member '{member_pointer}' is absent, expected {}",
                            stringify_json(item)
                        )],
                    }
                })
                .collect()
        }
        (JsonValue::Array(_) | JsonValue::Object(_), _) => {
            vec![mismatch(pointer, expected, actual)]
        }
        _ if expected == actual => Vec::new(),
        _ => vec![mismatch(pointer, expected, actual)],
    }
}

fn mismatch(pointer: &str, expected: &JsonValue, actual: &JsonValue) -> String {
    format!(
        "body at '{pointer}' is {}, expected {}",
        stringify_json(actual),
        stringify_json(expected)
    )
}
