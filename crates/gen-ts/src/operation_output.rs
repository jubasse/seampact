//! The answer type of an operation: the handler-side union of its responses, `{ status, body }`
//! with the unwrapped payload; the boundary adds the envelope and the derived headers, and
//! answers the derived 304.

use seampact_family_typescript::require_name;
use seampact_ir::{
    ContractIr, HandlerResultMember, Operation, PagingStyle, Response, ResponseShape,
    derivation_ids::CACHE_ETAG,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, TargetFailure, refuse_inconsistent_ir, refuse_not_generated_yet,
    refuse_unknown_value_at,
};

use crate::refusal_code;
use crate::type_expression::{REFUSED_TYPE, TypeContext, type_expression};

const JSON_MEDIA: &str = "application/json";

/// The response shapes the target knows and does not generate yet.
const NOT_GENERATED_SHAPES: &[&str] = &["binary", "redirect"];

/// The payload shapes of a response that has a body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PayloadShape {
    Item,
    Table,
    List,
    Page,
}

impl PayloadShape {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Table => "table",
            Self::List => "list",
            Self::Page => "page",
        }
    }
}

/// The declaration of the answer type of `operation`; the 304 that `cache.etag` derives is
/// answered by the boundary, never by the handler.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout lacks a name of the IR it was planned from.
pub fn operation_output_declaration(
    operation: &Operation,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let mut variants: Vec<String> = Vec::new();

    for (index, response) in operation.responses.iter().enumerate() {
        if response
            .derived_from
            .as_ref()
            .is_some_and(|derived| derived.derivation == CACHE_ETAG)
        {
            continue;
        }

        variants.push(response_variant(
            response,
            operation,
            &location.below(&["responses", &index.to_string()]),
            context,
        )?);
    }

    let type_name = &require_name(&context.layout.operation_type_names, &operation.id)?.output;
    let union = if variants.is_empty() {
        "never".to_owned()
    } else {
        variants.join(" | ")
    };

    Ok(format!(
        "/** The union of the operation's success responses, as its handler returns them. */\nexport type {type_name} = {union};"
    ))
}

/// The paging style of `operation`, when it names one the IR declares.
#[must_use]
pub fn paging_style_of<'ir>(
    operation: &Operation,
    ir: &'ir ContractIr,
) -> Option<&'ir PagingStyle> {
    let style_id = operation.paging.as_ref()?.style.as_ref()?;

    ir.pagings.get(style_id.as_str())
}

fn response_variant(
    response: &Response,
    operation: &Operation,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let status = format!("status: {};", response.status);

    refuse_handler_headers(response, location, context);

    match &response.shape {
        ResponseShape::Empty => Ok(format!("{{ {status} }}")),
        ResponseShape::Item => {
            payload_variant(response, PayloadShape::Item, operation, location, context)
        }
        ResponseShape::Table => {
            payload_variant(response, PayloadShape::Table, operation, location, context)
        }
        ResponseShape::Page => {
            payload_variant(response, PayloadShape::Page, operation, location, context)
        }
        ResponseShape::List => {
            payload_variant(response, PayloadShape::List, operation, location, context)
        }
        other => {
            let shape_location = location.below(&["shape"]);
            let shape = other.as_str();

            context
                .refusals
                .push(if NOT_GENERATED_SHAPES.contains(&shape) {
                    refuse_not_generated_yet(
                        NotGeneratedForm::ResponseShape,
                        &format!("A '{shape}' response"),
                        &shape_location,
                    )
                } else {
                    refuse_unknown_value_at(&shape_location, shape)
                });

            Ok(REFUSED_TYPE.to_owned())
        }
    }
}

fn refuse_handler_headers(
    response: &Response,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) {
    for (index, header) in response.headers.iter().enumerate() {
        if header.derived_from.is_some() {
            continue;
        }

        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ResponseHeader,
            &format!(
                "The response header '{}', written by the route,",
                header.name
            ),
            &location.below(&["headers", &index.to_string()]),
        ));
    }
}

fn payload_variant(
    response: &Response,
    shape: PayloadShape,
    operation: &Operation,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> Result<String, TargetFailure> {
    let status = format!("status: {};", response.status);

    if response.media.as_deref() != Some(JSON_MEDIA) {
        context.refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ResponseMedia,
            &format!(
                "A '{}' response body",
                response.media.as_deref().unwrap_or("missing")
            ),
            &location.below(&["media"]),
        ));
    }

    let Some(body) = &response.body else {
        context.refusals.push(refuse_inconsistent_ir(
            refusal_code::RESPONSE_BODY_MISSING,
            &format!("A '{}' response has no body", shape.as_str()),
            location,
        ));

        return Ok(REFUSED_TYPE.to_owned());
    };

    let payload = type_expression(body, &location.below(&["body"]), context)?;

    Ok(match shape {
        PayloadShape::Item => format!("{{ {status} body: {payload}; }}"),
        PayloadShape::Table => format!("{{ {status} body: Record<string, {payload}>; }}"),
        PayloadShape::List => format!("{{ {status} body: {payload}[]; }}"),
        PayloadShape::Page => {
            let page = page_result(&payload, operation, location, context);

            format!("{{ {status} body: {page}; }}")
        }
    })
}

fn page_result(
    item_type: &str,
    operation: &Operation,
    location: &IrLocation,
    context: &mut TypeContext<'_>,
) -> String {
    let Some(style) = paging_style_of(operation, context.ir) else {
        context.refusals.push(refuse_inconsistent_ir(
            refusal_code::RESPONSE_PAGE_STYLE_MISSING,
            "A page response has no paging style",
            location,
        ));

        return REFUSED_TYPE.to_owned();
    };

    let mut members: Vec<String> = Vec::new();

    for (index, member) in style.handler_result.iter().enumerate() {
        let member_location = IrLocation::root().below(&[
            "pagings",
            style.id.as_str(),
            "handlerResult",
            &index.to_string(),
        ]);

        if let Some(declaration) = handler_result_member(member) {
            members.push(declaration.to_owned());

            continue;
        }

        context
            .refusals
            .push(refuse_unknown_value_at(&member_location, member.as_str()));
        members.push(String::new());
    }

    format!("{{\nitems: {item_type}[];\n{}\n}}", members.join("\n"))
}

/// The member a handler returns beside a page's items, by paging style `handlerResult` value (ADR
/// 0002 section 14): a cursor is absent at its end of the list, every other member is always
/// returned.
const fn handler_result_member(member: &HandlerResultMember) -> Option<&'static str> {
    match member {
        HandlerResultMember::NextCursor => Some("nextCursor?: string;"),
        HandlerResultMember::PreviousCursor => Some("previousCursor?: string;"),
        HandlerResultMember::Total => Some("total: number;"),
        HandlerResultMember::More => Some("more: boolean;"),
        HandlerResultMember::NextSince => Some("nextSince: string;"),
        HandlerResultMember::Complete => Some("complete: boolean;"),
        HandlerResultMember::Unknown(_) => None,
    }
}
