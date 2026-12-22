use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{NamePattern, array_at, matching_at, object_at, string_at};

use crate::header_check::HeaderCheck;
use crate::header_map::check_header_name;
use crate::member_fault::{member_fault, optional_member};

const REQUEST_MEMBERS: [&str; 5] = ["method", "path", "query", "headers", "body"];

const METHOD: NamePattern = NamePattern {
    source: "^[A-Z]+$",
    matches: |text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_uppercase()),
};
const ENCODED_PATH: NamePattern = NamePattern {
    source: "^/[^?#]*$",
    matches: |text| text.starts_with('/') && !text.contains(['?', '#']),
};

/// The request a step's call must send.
#[derive(Debug, Clone)]
pub struct ExpectedRequest {
    /// The method, in upper case.
    pub method: String,
    /// The path as written on the wire, percent-encoded, without the query.
    pub path: String,
    /// The whole query, decoded: each name with its values in order; empty for no query.
    pub query: Vec<(String, Vec<String>)>,
    /// The headers to check; the others are ignored.
    pub headers: Vec<(String, HeaderCheck)>,
    /// The body in bare terms; `None` for no body.
    pub body: Option<JsonValue>,
}

impl ExpectedRequest {
    pub(crate) fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let request = object_at(Some(value), pointer, Some(&REQUEST_MEMBERS))?;
        let method = matching_at(request.get("method"), &format!("{pointer}/method"), METHOD)?;
        let path = matching_at(
            request.get("path"),
            &format!("{pointer}/path"),
            ENCODED_PATH,
        )?;

        let query_pointer = format!("{pointer}/query");
        let query = match optional_member(request.get("query"), &query_pointer)? {
            Some(query) => read_query(query, &query_pointer)?,
            None => Vec::new(),
        };

        let headers_pointer = format!("{pointer}/headers");
        let headers = match optional_member(request.get("headers"), &headers_pointer)? {
            Some(headers) => read_header_checks(headers, &headers_pointer)?,
            None => Vec::new(),
        };

        Ok(Self {
            method: method.to_owned(),
            path: path.to_owned(),
            query,
            headers,
            body: request.get("body").cloned(),
        })
    }
}

fn read_query(
    value: &JsonValue,
    pointer: &str,
) -> Result<Vec<(String, Vec<String>)>, JsonReadError> {
    object_at(Some(value), pointer, None)?
        .iter()
        .map(|(name, values)| {
            let values = read_query_values(values, &format!("{pointer}/{name}"))?;

            Ok((name.clone(), values))
        })
        .collect()
}

// One text, or a list for a name written in several pairs.
fn read_query_values(value: &JsonValue, pointer: &str) -> Result<Vec<String>, JsonReadError> {
    if let JsonValue::String(text) = value {
        return Ok(vec![text.clone()]);
    }

    let values = array_at(Some(value), pointer)
        .map_err(|_| member_fault(pointer, "a query value is a text or a list of texts"))?
        .iter()
        .enumerate()
        .map(|(index, text)| {
            string_at(Some(text), &format!("{pointer}/{index}")).map(str::to_owned)
        })
        .collect::<Result<Vec<_>, _>>()?;

    if values.is_empty() {
        return Err(member_fault(
            pointer,
            "a query name lists at least one text; leave it out otherwise",
        ));
    }

    Ok(values)
}

fn read_header_checks(
    value: &JsonValue,
    pointer: &str,
) -> Result<Vec<(String, HeaderCheck)>, JsonReadError> {
    object_at(Some(value), pointer, None)?
        .iter()
        .map(|(name, check)| {
            check_header_name(name, pointer)?;

            let check = HeaderCheck::read(check, &format!("{pointer}/{name}"))?;

            Ok((name.clone(), check))
        })
        .collect()
}
