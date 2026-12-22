//! The request of a step, sent as written so a malformed path or body reaches the server.

use seampact_json::{JsonObject, JsonReadError, JsonValue};
use seampact_test_harness::{
    NamePattern, is_whole_placeholder, matching_at, object_at, string_at, string_map_at,
};

use crate::member_checks::{is_lowercase_header_name, refusal, whole_number_at};
use crate::request_signature::RequestSignature;

const REQUEST_MEMBERS: [&str; 11] = [
    "method",
    "path",
    "query",
    "headers",
    "body",
    "bodyText",
    "compress",
    "cutCompressedBytes",
    "compressedMembers",
    "trailingText",
    "sign",
];
/// The members that only shape a compressed body.
const COMPRESSION_MEMBERS: [&str; 3] = ["cutCompressedBytes", "compressedMembers", "trailingText"];

const HTTP_METHOD: NamePattern = NamePattern {
    source: "^[A-Z]+$",
    matches: |text| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_uppercase()),
};

/// One request of a case.
#[derive(Debug, Clone, PartialEq)]
pub struct StepRequest {
    /// The method, uppercase.
    pub method: String,
    /// The path as written, or one placeholder holding a link a response wrote.
    pub path: String,
    /// The query, appended encoded.
    pub query: Option<JsonObject>,
    /// The headers, lowercase names, in the order written.
    pub headers: Vec<(String, String)>,
    /// The body, if the step sends one.
    pub body: Option<RequestBody>,
    /// The signature to compute over the body.
    pub sign: Option<RequestSignature>,
}

/// A body and how it is compressed before it is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestBody {
    /// What the body holds.
    pub content: BodyContent,
    /// How to compress it; `None` to send it as is.
    pub compression: Option<BodyCompression>,
}

/// What a body holds.
#[derive(Debug, Clone, PartialEq)]
pub enum BodyContent {
    /// Sent as JSON.
    Json(JsonValue),
    /// Sent as written, for a body that is not valid JSON.
    Text(String),
}

/// The compression of a body, with the ways a case damages the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyCompression {
    /// The content coding.
    pub coding: BodyCoding,
    /// Bytes dropped from the end, a stream cut before its end.
    pub cut_bytes: Option<usize>,
    /// The number of parts the body is split into, each its own member of one stream.
    pub members: Option<usize>,
    /// Text appended after the stream, bytes that start no member.
    pub trailing_text: Option<String>,
}

/// A content coding the runner compresses a request body in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyCoding {
    /// `gzip`.
    Gzip,
}

impl BodyCoding {
    /// The name in `content-encoding`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
        }
    }
}

impl StepRequest {
    pub(crate) fn read(value: Option<&JsonValue>, pointer: &str) -> Result<Self, JsonReadError> {
        let request = object_at(value, pointer, Some(&REQUEST_MEMBERS))?;
        let path = string_at(request.get("path"), &format!("{pointer}/path"))?.to_owned();

        check_members_agree(request, &path, pointer)?;

        let method = matching_at(
            request.get("method"),
            &format!("{pointer}/method"),
            HTTP_METHOD,
        )?
        .to_owned();
        let query = request
            .get("query")
            .map(|query| object_at(Some(query), &format!("{pointer}/query"), None).cloned())
            .transpose()?;
        let headers = match request.get("headers") {
            Some(headers) => read_headers(headers, &format!("{pointer}/headers"))?,
            None => Vec::new(),
        };
        let body = read_body(request, pointer)?;
        let sign = request
            .get("sign")
            .map(|sign| RequestSignature::read(sign, &format!("{pointer}/sign")))
            .transpose()?;

        Ok(Self {
            method,
            path,
            query,
            headers,
            body,
            sign,
        })
    }
}

fn check_members_agree(
    request: &JsonObject,
    path: &str,
    pointer: &str,
) -> Result<(), JsonReadError> {
    let path_pointer = format!("{pointer}/path");

    if !path.starts_with('/') && !is_whole_placeholder(path) {
        return Err(refusal(
            &path_pointer,
            "a path starts with '/' or is one placeholder",
        ));
    }

    if request.contains_key("body") && request.contains_key("bodyText") {
        return Err(refusal(
            pointer,
            "a request sends either `body` or `bodyText`, not both",
        ));
    }

    let has_body = request.contains_key("body") || request.contains_key("bodyText");

    if request.contains_key("compress") && !has_body {
        return Err(refusal(
            &format!("{pointer}/compress"),
            "`compress` needs a `body` or `bodyText` to compress",
        ));
    }

    for member in COMPRESSION_MEMBERS {
        if request.contains_key(member) && !request.contains_key("compress") {
            let reason = format!("`{member}` needs `compress`");

            return Err(refusal(&format!("{pointer}/{member}"), reason));
        }
    }

    Ok(())
}

fn read_headers(value: &JsonValue, pointer: &str) -> Result<Vec<(String, String)>, JsonReadError> {
    let headers = string_map_at(Some(value), pointer)?;

    for (name, _) in &headers {
        if !is_lowercase_header_name(name) {
            return Err(refusal(
                &format!("{pointer}/{name}"),
                "header names are lowercase",
            ));
        }
    }

    Ok(headers)
}

fn read_body(request: &JsonObject, pointer: &str) -> Result<Option<RequestBody>, JsonReadError> {
    let content = match (request.get("body"), request.get("bodyText")) {
        (Some(json), _) => BodyContent::Json(json.clone()),
        (None, Some(text)) => {
            let written = string_at(Some(text), &format!("{pointer}/bodyText"))?;

            BodyContent::Text(written.to_owned())
        }
        (None, None) => return Ok(None),
    };
    let compression = request
        .get("compress")
        .map(|coding| read_compression(coding, request, pointer))
        .transpose()?;

    Ok(Some(RequestBody {
        content,
        compression,
    }))
}

fn read_compression(
    coding: &JsonValue,
    request: &JsonObject,
    pointer: &str,
) -> Result<BodyCompression, JsonReadError> {
    let coding_pointer = format!("{pointer}/compress");

    if string_at(Some(coding), &coding_pointer)? != BodyCoding::Gzip.as_str() {
        let reason = format!("the coding is one of {}", BodyCoding::Gzip.as_str());

        return Err(refusal(&coding_pointer, reason));
    }

    let cut_bytes = count_at(
        request,
        "cutCompressedBytes",
        1,
        "`cutCompressedBytes` is a whole number of bytes, 1 or more",
        pointer,
    )?;
    let members = count_at(
        request,
        "compressedMembers",
        2,
        "`compressedMembers` is a whole number of members, 2 or more",
        pointer,
    )?;
    let trailing_text = request
        .get("trailingText")
        .map(|text| string_at(Some(text), &format!("{pointer}/trailingText")).map(str::to_owned))
        .transpose()?;

    Ok(BodyCompression {
        coding: BodyCoding::Gzip,
        cut_bytes,
        members,
        trailing_text,
    })
}

fn count_at(
    request: &JsonObject,
    member: &str,
    lowest: i64,
    reason: &str,
    pointer: &str,
) -> Result<Option<usize>, JsonReadError> {
    let Some(value) = request.get(member) else {
        return Ok(None);
    };
    let member_pointer = format!("{pointer}/{member}");
    let count = whole_number_at(Some(value), &member_pointer, lowest..=i64::MAX, reason)?;

    usize::try_from(count)
        .map(Some)
        .map_err(|_| refusal(&member_pointer, reason))
}
