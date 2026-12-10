//! The route table of one api, as every Python placement declares it: one route per operation,
//! named `seampact.<api>.<operationId>`, its path in the framework's placeholder syntax with each
//! placeholder named after the parameter's attribute, `GET` also serving `HEAD`, and literal
//! segments before placeholders at each depth. Static segments holding `{`, `}` or `?`, segments
//! a client sends percent-encoded, and segments that mix a placeholder with text are refused by
//! name.

use std::cmp::Ordering;

use seampact_ir::{ContractIr, HttpMethod, Operation, OperationId};
use seampact_plan::server_forms::{
    Delivery, Refusals, placeholder_wire_name, route_name as server_route_name,
};
use seampact_target::{IrLocation, TargetFailure};

use crate::python_names::member_identifier;

/// What a client sends unencoded in a path segment besides letters and digits (RFC 3986 `pchar`
/// without `%`).
const SENT_AS_IS: &str = "-._~!$&'()*+,;=:@";

/// The characters a static segment cannot hold: they mean something in a route.
const LITERAL_SYNTAX: [char; 3] = ['{', '}', '?'];

const HEAD_METHOD: &str = "HEAD";
const GET_METHOD: &str = "GET";

/// A literal segment's text, or a placeholder's wire name and attribute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteSegment {
    /// The literal text, or the placeholder's wire name.
    pub text: String,
    /// The attribute a placeholder is named after; `None` for a literal segment.
    pub attribute: Option<String>,
}

/// One operation's route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteEntry {
    /// The operation.
    pub operation_id: OperationId,
    /// The route's name.
    pub name: String,
    /// The HTTP methods it serves.
    pub methods: Vec<String>,
    /// The mount and the operation's path, as the contract writes them.
    pub contract_path: String,
    /// The path's segments.
    pub segments: Vec<RouteSegment>,
}

impl RouteEntry {
    /// The path with `{attribute}` placeholders, as Starlette, Django and Ninja name them.
    #[must_use]
    pub fn path(&self) -> String {
        self.segments
            .iter()
            .map(|segment| match &segment.attribute {
                None => format!("/{}", segment.text),
                Some(attribute) => format!("/{{{attribute}}}"),
            })
            .collect()
    }

    /// The placeholder segments, in path order.
    #[must_use]
    pub fn placeholders(&self) -> Vec<&RouteSegment> {
        self.segments
            .iter()
            .filter(|segment| segment.attribute.is_some())
            .collect()
    }
}

/// The routes of `ir` under `mount`, literal segments first at each depth; a path the targets
/// cannot place is refused and left out.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn route_table(
    ir: &ContractIr,
    mount: &str,
    refusals: &mut Refusals,
) -> Result<Vec<RouteEntry>, TargetFailure> {
    let mut entries: Vec<RouteEntry> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        if let Some(entry) = entry(ir.api.id.as_str(), operation, mount, &at, refusals)? {
            entries.push(entry);
        }
    }

    entries.sort_by(literals_first);

    Ok(entries)
}

fn entry(
    api_id: &str,
    operation: &Operation,
    mount: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<RouteEntry>, TargetFailure> {
    if let HttpMethod::Unknown(unknown) = &operation.method {
        refusals.unknown_value(&at.below(&["method"]), unknown.as_str());

        return Ok(None);
    }

    let method = operation.method.as_str().to_ascii_uppercase();
    let contract_path = format!("{mount}{}", operation.path);
    let mut segments: Vec<RouteSegment> = Vec::new();
    let mut every_segment_placed = true;

    for text in contract_path.split('/').skip(1) {
        match segment(text, operation, &at.below(&["path"]), refusals)? {
            Some(placed) => segments.push(placed),
            None => every_segment_placed = false,
        }
    }

    if !every_segment_placed {
        return Ok(None);
    }

    let methods = if method == GET_METHOD {
        vec![method, HEAD_METHOD.to_owned()]
    } else {
        vec![method]
    };

    Ok(Some(RouteEntry {
        operation_id: operation.id.clone(),
        name: server_route_name(api_id, operation.id.as_str()),
        methods,
        contract_path,
        segments,
    }))
}

fn segment(
    text: &str,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<RouteSegment>, TargetFailure> {
    if let Some(wire_name) = placeholder_wire_name(text) {
        return placeholder(wire_name, operation, at, refusals);
    }

    if text.contains('{') && text.contains('}') {
        refusals.waiting(
            "path.segment.mixed",
            &format!("The path segment '{text}', a placeholder mixed with text"),
            at,
            Delivery::Consumer,
        );

        return Ok(None);
    }

    if text.contains(LITERAL_SYNTAX) {
        refusals.waiting(
            "path.segment.literal",
            &format!("The static path segment '{text}', holding '{{', '}}' or '?'"),
            at,
            Delivery::Consumer,
        );

        return Ok(None);
    }

    if !text.chars().all(is_sent_as_is) {
        refusals.waiting(
            "path.segment.encoded",
            &format!("The static path segment '{text}', which a client percent-encodes"),
            at,
            Delivery::Consumer,
        );

        return Ok(None);
    }

    Ok(Some(RouteSegment {
        text: text.to_owned(),
        attribute: None,
    }))
}

fn is_sent_as_is(character: char) -> bool {
    character.is_ascii_alphanumeric() || SENT_AS_IS.contains(character)
}

fn placeholder(
    wire_name: &str,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<RouteSegment>, TargetFailure> {
    let param = operation
        .params
        .path
        .iter()
        .find(|param| param.name == wire_name);
    let attribute = match param {
        Some(param) => member_identifier(&param.name, None)?,
        None => None,
    };

    if attribute.is_none() {
        refusals.inconsistent(
            "path.param.missing",
            &format!("The path placeholder '{{{wire_name}}}' names no path parameter"),
            at,
        );

        return Ok(None);
    }

    Ok(Some(RouteSegment {
        text: wire_name.to_owned(),
        attribute,
    }))
}

// Literal segments sort before placeholders at the first depth where two paths differ in kind,
// else the shorter path first; a total order, so a stable sort gives the 1.x order.
fn literals_first(first: &RouteEntry, second: &RouteEntry) -> Ordering {
    for (mine, theirs) in first.segments.iter().zip(&second.segments) {
        match (mine.attribute.is_none(), theirs.attribute.is_none()) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
    }

    first.segments.len().cmp(&second.segments.len())
}
