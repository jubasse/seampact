use seampact_ir::{ContractIr, Operation, PagingStyle};
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_test_harness::{BareResponse, BareShape, FormatWriter, WrittenResponse};

use crate::client_suite_error::ClientSuiteError;
use crate::scripted_response::{ResponseContent, ScriptedResponse};

const CONTENT_TYPE: &str = "content-type";
/// The member of a page body that holds the items; the others are facts of the page.
const PAGE_ITEMS: &str = "items";

/// The bytes the fake server answers one request with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireResponse {
    /// The HTTP status.
    pub status: u16,
    /// The headers, in order: the content type, the format's, then the case's.
    pub headers: Vec<(String, String)>,
    /// The body; empty for none.
    pub body: Vec<u8>,
}

impl WireResponse {
    /// What `scripted` is on the wire for `operation` of `contract`.
    ///
    /// # Errors
    ///
    /// The operation's format cannot write the value so that a client gets all of it.
    pub fn of(
        scripted: &ScriptedResponse,
        contract: &ContractIr,
        operation: &Operation,
    ) -> Result<Self, ClientSuiteError> {
        let (mut headers, body) = match &scripted.content {
            ResponseContent::Raw { content_type, text } => (
                vec![(CONTENT_TYPE.to_owned(), content_type.clone())],
                text.clone().into_bytes(),
            ),
            ResponseContent::Shaped { shape, value } => {
                written_parts(*shape, value, contract, operation)?
            }
        };

        headers.extend(scripted.headers.iter().cloned());

        Ok(Self {
            status: scripted.status,
            headers,
            body,
        })
    }
}

type HeadersAndBody = (Vec<(String, String)>, Vec<u8>);

fn written_parts(
    shape: BareShape,
    value: &JsonValue,
    contract: &ContractIr,
    operation: &Operation,
) -> Result<HeadersAndBody, ClientSuiteError> {
    let written = written_response(shape, value, contract, operation)?;

    refuse_lost_parts(&written, contract, operation)?;

    let mut headers = Vec::with_capacity(written.headers.len() + 1);

    headers.extend(written.media.map(|media| (CONTENT_TYPE.to_owned(), media)));
    headers.extend(written.headers);

    let body = written
        .body
        .map_or_else(Vec::new, |body| stringify_json(&body).into_bytes());

    Ok((headers, body))
}

fn written_response(
    shape: BareShape,
    value: &JsonValue,
    contract: &ContractIr,
    operation: &Operation,
) -> Result<WrittenResponse, ClientSuiteError> {
    let format = contract
        .formats
        .get(operation.format.as_str())
        .ok_or_else(|| ClientSuiteError::UnknownFormat {
            api: contract.api.id.clone(),
            operation: operation.id.as_str().to_owned(),
            format: operation.format.as_str().to_owned(),
        })?;
    let (data, facts) = data_and_facts(shape, value);
    let writer = FormatWriter::try_new(format, paging_style_of(contract, operation))?;

    Ok(writer.write(BareResponse {
        shape,
        value: &data,
        facts: &facts,
        id_property: None,
    })?)
}

fn paging_style_of<'ir>(
    contract: &'ir ContractIr,
    operation: &Operation,
) -> Option<&'ir PagingStyle> {
    let style = operation.paging.as_ref()?.style.as_ref()?;

    contract.pagings.get(style.as_str())
}

// A case writes a page as its `items` and one member per paging fact.
fn data_and_facts(shape: BareShape, value: &JsonValue) -> (JsonValue, JsonObject) {
    let mut facts = JsonObject::new();

    let (BareShape::Page, JsonValue::Object(page)) = (shape, value) else {
        return (value.clone(), facts);
    };

    let mut items = JsonValue::Null;

    for (name, member) in page {
        if name == PAGE_ITEMS {
            items = member.clone();
        } else {
            facts.insert(name.clone(), member.clone());
        }
    }

    (items, facts)
}

fn refuse_lost_parts(
    written: &WrittenResponse,
    contract: &ContractIr,
    operation: &Operation,
) -> Result<(), ClientSuiteError> {
    let lost: Vec<String> = written
        .unwritten_facts
        .iter()
        .map(|name| format!("the fact '{name}'"))
        .chain(
            written
                .unread_members
                .iter()
                .map(|name| format!("the member '{name}'")),
        )
        .collect();

    if lost.is_empty() {
        return Ok(());
    }

    Err(ClientSuiteError::UnwritableResponse {
        api: contract.api.id.clone(),
        operation: operation.id.as_str().to_owned(),
        reason: format!("no part of it carries {}", lost.join(", ")),
    })
}
