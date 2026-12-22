use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{NamePattern, matching_at, object_at};

use crate::header_map::header_map_at;
use crate::member_fault::{member_fault, optional_member};

const CALL_MEMBERS: [&str; 5] = ["api", "operation", "input", "clientHeaders", "timeoutMs"];
const INPUT_MEMBERS: [&str; 4] = ["path", "query", "headers", "body"];

const NAME: NamePattern = NamePattern {
    source: "^[a-z][A-Za-z0-9]*$",
    matches: is_camel_name,
};

fn is_camel_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_lowercase())
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// The call of one step: what the driver hands to the generated client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCall {
    /// The api of the generated client.
    pub api: String,
    /// The operation, also the method name.
    pub operation: String,
    /// The request the method takes: `path`, `query`, `headers` and `body`; `None` for none.
    pub input: Option<JsonValue>,
    /// The headers the client is created with.
    pub client_headers: Vec<(String, String)>,
    /// The timeout of the call, in milliseconds.
    pub timeout_ms: Option<u64>,
}

impl ClientCall {
    pub(crate) fn read(value: Option<&JsonValue>, pointer: &str) -> Result<Self, JsonReadError> {
        let call = object_at(value, pointer, Some(&CALL_MEMBERS))?;
        let api = matching_at(call.get("api"), &format!("{pointer}/api"), NAME)?;
        let operation = matching_at(call.get("operation"), &format!("{pointer}/operation"), NAME)?;

        let input_pointer = format!("{pointer}/input");
        let input = optional_member(call.get("input"), &input_pointer)?;

        if let Some(input) = input {
            check_input(input, &input_pointer)?;
        }

        let headers_pointer = format!("{pointer}/clientHeaders");
        let client_headers = match optional_member(call.get("clientHeaders"), &headers_pointer)? {
            Some(headers) => header_map_at(Some(headers), &headers_pointer)?,
            None => Vec::new(),
        };

        let timeout_pointer = format!("{pointer}/timeoutMs");
        let timeout_ms = optional_member(call.get("timeoutMs"), &timeout_pointer)?
            .map(|timeout| read_timeout(timeout, &timeout_pointer))
            .transpose()?;

        Ok(Self {
            api: api.to_owned(),
            operation: operation.to_owned(),
            input: input.cloned(),
            client_headers,
            timeout_ms,
        })
    }
}

fn check_input(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    let input = object_at(Some(value), pointer, Some(&INPUT_MEMBERS))?;

    for member in ["path", "query"] {
        if let Some(values) = input.get(member) {
            object_at(Some(values), &format!("{pointer}/{member}"), None)?;
        }
    }

    if let Some(headers) = input.get("headers") {
        header_map_at(Some(headers), &format!("{pointer}/headers"))?;
    }

    Ok(())
}

fn read_timeout(value: &JsonValue, pointer: &str) -> Result<u64, JsonReadError> {
    let refused = || {
        member_fault(
            pointer,
            "`timeoutMs` is a whole number of milliseconds above 0",
        )
    };

    let JsonValue::Number(number) = value else {
        return Err(refused());
    };

    if !number.is_integer() || number.to_f64() < 1.0 {
        return Err(refused());
    }

    format!("{}", number.to_f64())
        .parse()
        .map_err(|_| refused())
}
