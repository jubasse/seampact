//! Checks the lines an app logged while one step ran against the step's log lines expectation.

use seampact_json::{JsonValue, stringify_json};

use crate::step_expectation::LogLinesExpectation;

/// Every mismatch: a `contains` text no line holds, or an `excludes` text some line holds.
#[must_use]
pub fn check_log_lines(expectation: &LogLinesExpectation, lines: &[String]) -> Vec<String> {
    let missing = expectation
        .contains
        .iter()
        .filter(|text| !lines.iter().any(|line| line.contains(text.as_str())))
        .map(|text| {
            format!(
                "no log line holds {}; lines: {}",
                stringify_json(&JsonValue::text(text)),
                listed(lines.iter())
            )
        });
    let leaked = expectation.excludes.iter().filter_map(|text| {
        let leaking: Vec<&String> = lines
            .iter()
            .filter(|line| line.contains(text.as_str()))
            .collect();

        if leaking.is_empty() {
            return None;
        }

        Some(format!(
            "a log line holds {}: {}",
            stringify_json(&JsonValue::text(text)),
            listed(leaking.into_iter())
        ))
    });

    missing.chain(leaked).collect()
}

fn listed<'lines>(lines: impl Iterator<Item = &'lines String>) -> String {
    let items = lines.map(|line| JsonValue::text(line)).collect();

    stringify_json(&JsonValue::Array(items))
}
