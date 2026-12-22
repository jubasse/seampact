//! What the response of a step must show.

use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{
    HeaderCheck, array_at, header_checks_at, object_at, status_at, string_at,
};

use crate::member_checks::{refusal, strings_at};

const EXPECT_MEMBERS: [&str; 6] = [
    "status", "headers", "body", "bodyText", "absent", "logLines",
];
const LOG_LINES_MEMBERS: [&str; 2] = ["contains", "excludes"];

/// The expectation of a step.
#[derive(Debug, Clone)]
pub struct StepExpectation {
    /// The HTTP status.
    pub status: u16,
    /// The header checks by lowercase name, in the order written.
    pub headers: Vec<(String, HeaderCheck)>,
    /// The check of the body, if any.
    pub body: Option<BodyExpectation>,
    /// JSON pointers the body must hold nothing at.
    pub absent: Vec<String>,
    /// What the lines the app logged while the step ran must show.
    pub log_lines: Option<LogLinesExpectation>,
}

/// How the body is checked.
#[derive(Debug, Clone, PartialEq)]
pub enum BodyExpectation {
    /// Objects member by member, arrays element by element, other values by equality.
    Subset(JsonValue),
    /// The exact text.
    Text(String),
}

/// Some line holds each `contains` text and no line holds a text of `excludes`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLinesExpectation {
    /// The texts some line holds.
    pub contains: Vec<String>,
    /// The texts no line holds, such as a sensitive value the step sent.
    pub excludes: Vec<String>,
}

impl StepExpectation {
    pub(crate) fn read(value: Option<&JsonValue>, pointer: &str) -> Result<Self, JsonReadError> {
        let expect = object_at(value, pointer, Some(&EXPECT_MEMBERS))?;

        if expect.contains_key("body") && expect.contains_key("bodyText") {
            return Err(refusal(
                pointer,
                "an expectation checks either `body` or `bodyText`, not both",
            ));
        }

        let status = status_at(expect.get("status"), &format!("{pointer}/status"))?;
        let headers = match expect.get("headers") {
            Some(headers) => read_header_checks(headers, &format!("{pointer}/headers"))?,
            None => Vec::new(),
        };
        let body = match (expect.get("body"), expect.get("bodyText")) {
            (Some(subset), _) => Some(BodyExpectation::Subset(subset.clone())),
            (None, Some(text)) => {
                let written = string_at(Some(text), &format!("{pointer}/bodyText"))?;

                Some(BodyExpectation::Text(written.to_owned()))
            }
            (None, None) => None,
        };
        let absent = match expect.get("absent") {
            Some(absent) => read_absent_pointers(absent, &format!("{pointer}/absent"))?,
            None => Vec::new(),
        };
        let log_lines = expect
            .get("logLines")
            .map(|lines| LogLinesExpectation::read(lines, &format!("{pointer}/logLines")))
            .transpose()?;

        Ok(Self {
            status,
            headers,
            body,
            absent,
            log_lines,
        })
    }
}

// The shared reader also accepts `pattern`, which no server case uses.
fn read_header_checks(
    value: &JsonValue,
    pointer: &str,
) -> Result<Vec<(String, HeaderCheck)>, JsonReadError> {
    let checks = header_checks_at(Some(value), pointer)?;

    if let Some((name, _)) = checks
        .iter()
        .find(|(_, check)| matches!(check, HeaderCheck::Pattern(_)))
    {
        return Err(refusal(
            &format!("{pointer}/{name}/pattern"),
            "a server case takes no `pattern`; use one of equals, contains, excludes, absent",
        ));
    }

    Ok(checks)
}

impl LogLinesExpectation {
    fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let lines = object_at(Some(value), pointer, Some(&LOG_LINES_MEMBERS))?;

        if !lines.contains_key("contains") && !lines.contains_key("excludes") {
            return Err(refusal(
                pointer,
                "a log lines expectation holds `contains`, `excludes` or both",
            ));
        }

        let texts = |member: &str| match lines.get(member) {
            Some(value) => read_texts(value, &format!("{pointer}/{member}")),
            None => Ok(Vec::new()),
        };

        Ok(Self {
            contains: texts("contains")?,
            excludes: texts("excludes")?,
        })
    }
}

fn read_texts(value: &JsonValue, pointer: &str) -> Result<Vec<String>, JsonReadError> {
    if array_at(Some(value), pointer)?.is_empty() {
        return Err(refusal(pointer, "the list holds at least one text"));
    }

    let texts = strings_at(Some(value), pointer)?;

    if let Some(index) = texts.iter().position(String::is_empty) {
        return Err(refusal(
            &format!("{pointer}/{index}"),
            "a text is not empty",
        ));
    }

    Ok(texts)
}

fn read_absent_pointers(value: &JsonValue, pointer: &str) -> Result<Vec<String>, JsonReadError> {
    if array_at(Some(value), pointer)?.is_empty() {
        return Err(refusal(pointer, "`absent` lists at least one JSON pointer"));
    }

    let pointers = strings_at(Some(value), pointer)?;

    if let Some(index) = pointers.iter().position(|absent| !absent.starts_with('/')) {
        return Err(refusal(
            &format!("{pointer}/{index}"),
            "a JSON pointer to a member starts with `/`",
        ));
    }

    Ok(pointers)
}
