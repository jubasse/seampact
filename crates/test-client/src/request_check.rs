use std::collections::BTreeMap;

use seampact_json::{JsonValue, stringify_json};
use url::form_urlencoded;

use crate::expected_request::ExpectedRequest;
use crate::http_message::HttpRequest;

/// Why `request` is not the request a case expects; empty when it is.
pub(crate) fn request_failures(expected: &ExpectedRequest, request: &HttpRequest) -> Vec<String> {
    let (path, query) = request
        .target
        .split_once('?')
        .map_or((request.target.as_str(), ""), |(path, query)| (path, query));
    let mut failures = Vec::new();

    if request.method != expected.method {
        failures.push(format!(
            "the method is {}, expected {}",
            request.method, expected.method
        ));
    }

    if decoded_segments(path) != decoded_segments(&expected.path) {
        failures.push(format!("the path is {path}, expected {}", expected.path));
    }

    failures.extend(query_failure(&expected.query, query, &request.target));

    for (name, check) in &expected.headers {
        failures.extend(check.failures(name, request.header(name).as_deref()));
    }

    failures.extend(body_failure(expected.body.as_ref(), &request.body));

    failures
}

fn decoded_segments(path: &str) -> Vec<String> {
    path.split('/').map(percent_decoded).collect()
}

// The form decoder of one pair is a percent decoder once its three special bytes are escaped.
fn percent_decoded(segment: &str) -> String {
    let escaped = segment
        .replace('+', "%2B")
        .replace('&', "%26")
        .replace('=', "%3D");

    form_urlencoded::parse(escaped.as_bytes())
        .map(|(decoded, _)| decoded.into_owned())
        .collect()
}

// Names in any order, the values of one name in the order sent.
fn query_failure(expected: &[(String, Vec<String>)], query: &str, target: &str) -> Option<String> {
    let mut sent: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        sent.entry(name.into_owned())
            .or_default()
            .push(value.into_owned());
    }

    let expected_names: BTreeMap<String, Vec<String>> = expected.iter().cloned().collect();
    let has_needless_mark = expected.is_empty() && target.contains('?');

    (sent != expected_names || has_needless_mark).then(|| {
        let written: Vec<String> = expected_names
            .iter()
            .map(|(name, values)| format!("{name}={values:?}"))
            .collect();

        format!(
            "the query of {target} is not expected: {}",
            if written.is_empty() {
                "no query".to_owned()
            } else {
                written.join(" ")
            }
        )
    })
}

fn body_failure(expected: Option<&JsonValue>, body: &[u8]) -> Option<String> {
    let Some(expected) = expected else {
        return (!body.is_empty()).then(|| {
            format!(
                "the request has a body, expected none: {}",
                String::from_utf8_lossy(body)
            )
        });
    };

    match serde_json::from_slice::<JsonValue>(body) {
        Ok(sent) if sent == *expected => None,
        Ok(sent) => Some(format!(
            "the body is {}, expected {}",
            stringify_json(&sent),
            stringify_json(expected)
        )),
        Err(error) => Some(format!(
            "the body '{}' is not JSON ({error}), expected {}",
            String::from_utf8_lossy(body),
            stringify_json(expected)
        )),
    }
}
