//! Turns the request of a step into the bytes to send: placeholders filled, body compressed and
//! signed.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::write::GzEncoder;
use seampact_json::{JsonValue, stringify_json};
use seampact_test_harness::{Placeholders, is_whole_placeholder};
use url::form_urlencoded;

use crate::http_target::OutgoingRequest;
use crate::step_error::StepError;
use crate::step_request::{BodyCompression, BodyContent, StepRequest};

/// The origin a captured link is resolved under; only its path and query are sent to the target.
const RESOLUTION_ORIGIN: &str = "http://target.invalid";
const JSON_MEDIA: &str = "application/json";
const CONTENT_TYPE: &str = "content-type";
const CONTENT_ENCODING: &str = "content-encoding";
/// The characters `fetch` trims from a header value.
const HEADER_WHITESPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// The request to send; `capture_targets` holds, per capture name, the path and query of the
/// request whose response it came from.
pub(crate) fn outgoing_request(
    request: &StepRequest,
    scope: &mut Placeholders,
    capture_targets: &BTreeMap<String, String>,
) -> Result<OutgoingRequest, StepError> {
    let path = filled_path(&request.path, scope, capture_targets)?;
    let target = format!("{path}{}", query_of(request, &path, scope)?);
    let mut headers = Vec::with_capacity(request.headers.len());

    for (name, value) in &request.headers {
        let filled = scope.fill_text(value)?;

        headers.push((
            name.clone(),
            filled.trim_matches(HEADER_WHITESPACE).to_owned(),
        ));
    }

    let body = match &request.body {
        Some(body) => Some(match &body.content {
            BodyContent::Text(text) => scope.fill_text(text)?,
            BodyContent::Json(json) => stringify_json(&scope.fill(json)?),
        }),
        None => None,
    };

    if body.is_some() && !has_header(&headers, CONTENT_TYPE) {
        headers.push((CONTENT_TYPE.to_owned(), JSON_MEDIA.to_owned()));
    }

    if let Some(sign) = &request.sign {
        // The signature covers the body before it is compressed, as a target verifies the
        // decoded body.
        let signed = body.as_deref().unwrap_or_default();
        let secret = scope.fill_text(&sign.secret)?;
        let value = sign.header_value(&secret, signed, now_unix_seconds())?;

        headers.retain(|(name, _)| *name != sign.header);
        headers.push((sign.header.clone(), value));
    }

    let compression = request
        .body
        .as_ref()
        .and_then(|body| body.compression.as_ref());
    let body = match (body, compression) {
        (Some(body), Some(compression)) => {
            if !has_header(&headers, CONTENT_ENCODING) {
                headers.push((
                    CONTENT_ENCODING.to_owned(),
                    compression.coding.as_str().to_owned(),
                ));
            }

            Some(compressed(&body, compression).map_err(StepError::Compression)?)
        }
        (body, _) => body.map(String::into_bytes),
    };

    Ok(OutgoingRequest {
        method: request.method.clone(),
        path,
        target,
        headers,
        body,
    })
}

fn has_header(headers: &[(String, String)], wanted: &str) -> bool {
    headers.iter().any(|(name, _)| name == wanted)
}

// A clock before 1970 signs as 1970, which the server then refuses.
fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

// A path filled from a response (`{{nextPage}}`) must stay on the target: `@host/x` or `//host/x`
// would send the request and its credentials elsewhere. A path that is one captured link alone is
// resolved against the URL of the request it came from (RFC 3986).
fn filled_path(
    path: &str,
    scope: &mut Placeholders,
    capture_targets: &BTreeMap<String, String>,
) -> Result<String, StepError> {
    let filled = scope.fill_text(path)?;

    if filled.starts_with('/') && !filled.starts_with("//") {
        return Ok(filled);
    }

    let captured_from = is_whole_placeholder(path)
        .then(|| path.trim_start_matches('{').trim_end_matches('}'))
        .and_then(|name| capture_targets.get(name));
    let resolved = captured_from.and_then(|from| {
        let base = url::Url::parse(&format!("{RESOLUTION_ORIGIN}{from}")).ok()?;

        base.join(&filled).ok()
    });

    match resolved {
        Some(link) if link.origin().ascii_serialization() == RESOLUTION_ORIGIN => {
            let query = link
                .query()
                .filter(|query| !query.is_empty())
                .map(|query| format!("?{query}"))
                .unwrap_or_default();

            Ok(format!("{}{query}", link.path()))
        }
        _ => Err(StepError::PathOffTarget {
            path: path.to_owned(),
            filled,
        }),
    }
}

// The `query` member, encoded as `URLSearchParams` writes it.
fn query_of(
    request: &StepRequest,
    path: &str,
    scope: &mut Placeholders,
) -> Result<String, StepError> {
    let Some(query) = &request.query else {
        return Ok(String::new());
    };
    let mut parameters = form_urlencoded::Serializer::new(String::new());

    for (name, value) in query {
        let text = match scope.fill(value)? {
            JsonValue::String(text) => text,
            filled => stringify_json(&filled),
        };

        parameters.append_pair(name, &text);
    }

    let separator = if path.contains('?') { '&' } else { '?' };

    Ok(format!("{separator}{}", parameters.finish()))
}

// The body as one gzip stream of `members` members, then damaged as the case asks.
fn compressed(body: &str, compression: &BodyCompression) -> std::io::Result<Vec<u8>> {
    let characters: Vec<char> = body.chars().collect();
    let part_length = characters
        .len()
        .div_ceil(compression.members.unwrap_or(1))
        .max(1);
    let mut stream = Vec::new();

    for part in characters.chunks(part_length) {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());

        encoder.write_all(part.iter().collect::<String>().as_bytes())?;
        stream.extend(encoder.finish()?);
    }

    stream.extend_from_slice(
        compression
            .trailing_text
            .as_deref()
            .unwrap_or_default()
            .as_bytes(),
    );
    stream.truncate(
        stream
            .len()
            .saturating_sub(compression.cut_bytes.unwrap_or(0)),
    );

    Ok(stream)
}
