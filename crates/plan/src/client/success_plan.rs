//! How the client reads each success response of an operation: its payload path, or its page
//! facts.

use seampact_ir::derivation_ids::{CACHE_ETAG, PAGING_PARAMS};
use seampact_ir::{
    ContractIr, Idempotency, Operation, PagingPosition, Response, ResponseShape, WireFormat,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet, refuse_unknown_value_at,
};

use super::success_reader::{page_reader_of, payload_path_of};
use super::{PayloadShape, SuccessPlan};
use crate::{JSON_MEDIA_TYPE, refuse_page_without_paging_style, refuse_response_shape};

const ETAG_HEADER: &str = "etag";
const NOT_MODIFIED: i64 = 304;

/// The success plans of `operation`, in its responses' order; the derived `304` is left out.
pub(super) fn success_plans(
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<SuccessPlan> {
    let mut plans: Vec<SuccessPlan> = Vec::new();

    for (index, response) in operation.responses.iter().enumerate() {
        if is_derived_not_modified(response) {
            continue;
        }

        let response_location = location.below(&["responses", &index.to_string()]);

        refuse_response_headers(response, operation, &response_location, refusals);

        plans.extend(success_plan(
            response,
            operation,
            ir,
            &response_location,
            refusals,
        ));
    }

    plans
}

/// Whether `response` is the `304` that `cache.etag` derives.
pub(super) fn is_derived_not_modified(response: &Response) -> bool {
    response.status == NOT_MODIFIED
        && response
            .derived_from
            .as_ref()
            .is_some_and(|derived| derived.derivation == CACHE_ETAG)
}

fn success_plan(
    response: &Response,
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<SuccessPlan> {
    let status = response.status;
    // An undeclared format is refused once for the api, by the client target.
    let format = ir.formats.get(operation.format.as_str());

    if response.shape == ResponseShape::Empty {
        return vec![SuccessPlan::Empty { status }];
    }

    if let Some(shape) = payload_shape_of(&response.shape) {
        refuse_non_json_body(response, location, refusals);

        let Some(format) = format else {
            return Vec::new();
        };
        let format_shape_location =
            IrLocation::root().below(&["formats", format.id.as_str(), "success", shape.as_str()]);
        let body = match shape {
            PayloadShape::Item => &format.success.item.body,
            PayloadShape::Table => &format.success.table.body,
            PayloadShape::List => &format.success.list.body,
        };
        let payload = payload_path_of(body, &format_shape_location.below(&["body"]), refusals);

        return match payload {
            Some(payload) => vec![SuccessPlan::Payload {
                status,
                shape,
                payload,
            }],
            None => Vec::new(),
        };
    }

    if response.shape == ResponseShape::Page {
        refuse_non_json_body(response, location, refusals);

        return match format {
            Some(format) => page_plan(response, operation, ir, format, location, refusals),
            None => Vec::new(),
        };
    }

    refusals.push(refuse_response_shape(
        response.shape.as_str(),
        &location.below(&["shape"]),
    ));

    Vec::new()
}

/// The payload shape `shape` names, `None` for any other shape.
fn payload_shape_of(shape: &ResponseShape) -> Option<PayloadShape> {
    match shape {
        ResponseShape::Item => Some(PayloadShape::Item),
        ResponseShape::Table => Some(PayloadShape::Table),
        ResponseShape::List => Some(PayloadShape::List),
        _ => None,
    }
}

fn refuse_non_json_body(response: &Response, location: &IrLocation, refusals: &mut Vec<Refusal>) {
    if response.media.as_deref() == Some(JSON_MEDIA_TYPE) {
        return;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::ResponseMedia,
        &format!(
            "A '{}' response body",
            response.media.as_deref().unwrap_or("missing")
        ),
        &location.below(&["media"]),
    ));
}

fn page_plan(
    response: &Response,
    operation: &Operation,
    ir: &ContractIr,
    format: &WireFormat,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<SuccessPlan> {
    let style = operation
        .paging
        .as_ref()
        .and_then(|paging| paging.style.as_ref())
        .and_then(|style_id| ir.pagings.get(style_id.as_str()));

    let Some(style) = style else {
        refusals.push(refuse_page_without_paging_style(location));

        return Vec::new();
    };

    if let PagingPosition::Unknown(_) = &style.position {
        refusals.push(refuse_unknown_value_at(
            &IrLocation::root().below(&["pagings", style.id.as_str(), "position"]),
            style.position.as_str(),
        ));
    }

    let Some(reader) = page_reader_of(style, format, refusals) else {
        return Vec::new();
    };

    vec![SuccessPlan::Page {
        status: response.status,
        items: reader.items,
        facts: reader.facts,
    }]
}

fn refuse_response_headers(
    response: &Response,
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    let replay_header = match &operation.idempotency {
        Some(Idempotency::Derived(policy)) => Some(policy.replay_header.to_lowercase()),
        _ => None,
    };

    for (index, header) in response.headers.iter().enumerate() {
        let name = header.name.to_lowercase();
        let derivation = header
            .derived_from
            .as_ref()
            .map(|derived| &derived.derivation);
        let is_read = (response.shape == ResponseShape::Page && derivation == Some(&PAGING_PARAMS))
            || (name == ETAG_HEADER && derivation == Some(&CACHE_ETAG))
            || replay_header.as_deref() == Some(name.as_str());

        if is_read {
            continue;
        }

        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ResponseHeader,
            &format!("The response header '{}'", header.name),
            &location.below(&["headers", &index.to_string()]),
        ));
    }
}
