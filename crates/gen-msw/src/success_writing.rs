//! How a declared success is written on the wire: a payload in the format's success body, a page
//! in the paging style's, or no body.

use seampact_ir::{ContractIr, HandlerResultMember, Operation, Template, WireFormat};
use seampact_plan::JSON_MEDIA_TYPE;
use seampact_plan::client::{FactSource, PageFact, PayloadShape, SuccessPlan};
use seampact_plan::paging::{page_body_location, page_body_template};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

use crate::mock_plan::format_of;

const PAYLOAD_SLOT: &str = "payload";
const ITEMS_SLOT: &str = "items";

/// A page fact the handler result gives, with where the client reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct PageFactWriting {
    /// The fact's response role.
    pub role: String,
    /// Where the client finds it.
    pub source: FactSource,
}

/// How one declared success is written.
#[derive(Debug, Clone, PartialEq)]
pub enum SuccessWriting {
    /// A success with no body.
    Empty {
        /// The response status.
        status: i64,
    },
    /// An item, table or list body, its payload at `payload`.
    Payload {
        /// The response status.
        status: i64,
        /// The media type.
        media: String,
        /// The member path of the payload in the body.
        payload: Vec<String>,
    },
    /// A page of a paged list.
    Page {
        /// The response status.
        status: i64,
        /// The media type.
        media: String,
        /// The member path of the items in the body.
        items: Vec<String>,
        /// The facts the handler result gives.
        facts: Vec<PageFactWriting>,
    },
}

impl SuccessWriting {
    /// The response status.
    #[must_use]
    pub const fn status(&self) -> i64 {
        match self {
            Self::Empty { status } | Self::Payload { status, .. } | Self::Page { status, .. } => {
                *status
            }
        }
    }
}

/// The writing of `success`; none when the operation's format is not declared (the generator
/// refuses that elsewhere), and a refusal for each member of the body the mock does not fill.
pub fn success_writing(
    success: &SuccessPlan,
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<SuccessWriting> {
    match success {
        SuccessPlan::Empty { status } => vec![SuccessWriting::Empty { status: *status }],
        SuccessPlan::Page {
            status,
            items,
            facts,
        } => {
            if format_of(ir, operation).is_none() {
                return Vec::new();
            }

            vec![page_writing(
                *status, items, facts, operation, ir, location, refusals,
            )]
        }
        SuccessPlan::Payload {
            status,
            shape,
            payload,
        } => {
            let Some(format) = format_of(ir, operation) else {
                return Vec::new();
            };

            vec![payload_writing(*status, *shape, payload, format, refusals)]
        }
    }
}

/// The writing of a payload: a refusal for each member of the format's success body the mock
/// does not fill.
fn payload_writing(
    status: i64,
    shape: PayloadShape,
    payload: &[String],
    format: &WireFormat,
    refusals: &mut Vec<Refusal>,
) -> SuccessWriting {
    let shape_location =
        IrLocation::root().below(&["formats", format.id.as_str(), "success", shape.as_str()]);
    let shape_body = match shape {
        PayloadShape::Item => &format.success.item.body,
        PayloadShape::Table => &format.success.table.body,
        PayloadShape::List => &format.success.list.body,
    };

    refuse_unwritten_members(
        shape_body,
        &[PAYLOAD_SLOT],
        &shape_location.below(&["body"]),
        refusals,
    );

    SuccessWriting::Payload {
        status,
        media: JSON_MEDIA_TYPE.to_owned(),
        payload: payload.to_vec(),
    }
}

/// The writing of a page: the facts the handler result gives, a refusal for each fact it does not
/// and for each body member the mock does not fill.
fn page_writing(
    status: i64,
    items: &[String],
    facts: &[PageFact],
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SuccessWriting {
    let style = operation
        .paging
        .as_ref()
        .and_then(|paging| paging.style.as_ref())
        .and_then(|style_id| ir.pagings.get(style_id.as_str()));
    let handler_result: &[HandlerResultMember] =
        style.map_or_else(Default::default, |style| style.handler_result.as_slice());
    let written: Vec<&PageFact> = facts
        .iter()
        .filter(|fact| {
            handler_result
                .iter()
                .any(|member| member.as_str() == fact.role)
        })
        .collect();
    let written_rels: Vec<&str> = written
        .iter()
        .filter_map(|fact| match &fact.source {
            FactSource::LinkParam { rel, .. } => Some(rel.as_str()),
            _ => None,
        })
        .collect();

    for fact in facts {
        let is_written = handler_result
            .iter()
            .any(|member| member.as_str() == fact.role);
        let is_derived = matches!(
            &fact.source,
            FactSource::Link { rel } if written_rels.contains(&rel.as_str())
        );

        if is_written || is_derived {
            continue;
        }

        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::MockPageFact,
            &format!(
                "A page fact '{}' the handler result does not give",
                fact.role
            ),
            &location.below(&["paging"]),
        ));
    }

    let body = page_body_template(ir, operation);
    let body_facts: Vec<&str> = written
        .iter()
        .filter(|fact| matches!(fact.source, FactSource::Body { .. }))
        .map(|fact| fact.role.as_str())
        .collect();

    if let Some(body) = body {
        let mut written_slots = vec![ITEMS_SLOT];

        written_slots.extend(body_facts);

        refuse_unwritten_members(
            body,
            &written_slots,
            &page_body_location(ir, operation),
            refusals,
        );
    }

    SuccessWriting::Page {
        status,
        media: JSON_MEDIA_TYPE.to_owned(),
        items: items.to_vec(),
        facts: written
            .iter()
            .map(|fact| PageFactWriting {
                role: fact.role.clone(),
                source: fact.source.clone(),
            })
            .collect(),
    }
}

/// A refusal for each member of a success body the mock does not fill: a slot outside
/// `written_slots`, or any template other than a plain object of members.
fn refuse_unwritten_members(
    template: &Template,
    written_slots: &[&str],
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    if let Template::Slot(slot) = template
        && written_slots.contains(&slot.slot.as_str())
    {
        return;
    }

    if let Template::Object(object) = template
        && object.merge.is_none()
    {
        for (index, member) in object.members.iter().enumerate() {
            refuse_unwritten_members(
                &member.value,
                written_slots,
                &location.below(&["members", &index.to_string(), "value"]),
                refusals,
            );
        }

        return;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::MockEnvelopeMember,
        &format!(
            "A success body member of kind '{}' the mock does not fill",
            template.tag()
        ),
        location,
    ));
}
