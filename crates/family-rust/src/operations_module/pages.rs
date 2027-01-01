//! The page a list answers: the struct its handler returns, and the reply the boundary renders from it.

use seampact_ir::{HandlerResultMember, Operation, Response, TypeUse};
use seampact_plan::paging::paging_entry;
use seampact_plan::refuse_page_without_paging_style;
use seampact_plan::server_forms::{Delivery, is_sensitive};
use seampact_target::IrLocation;

use super::results::Success;
use super::{OperationsModule, STRUCT_DERIVES, plain_field};
use crate::rust_names::{OperationOutcomeNames, page_response};
use crate::rust_struct::write_struct;
use crate::rust_writer::RustWriter;

/// The runtime names of a page, imported only by an api that has one.
pub(super) const PAGE_IMPORT: &str = "use ::seampact_runtime::{PageFacts, PageRequest};";
const ITEMS_FIELD: &str = "items";
/// How many members `PageFacts` has.
const PAGE_FACTS_MEMBERS: usize = 6;
const DEFAULT_FACTS: &str = "PageFacts::default()";

/// What a handler returns beside the items of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PageFact {
    NextCursor,
    PreviousCursor,
    NextSince,
    Total,
    More,
    Complete,
}

impl PageFact {
    const fn of(member: &HandlerResultMember) -> Option<Self> {
        match member {
            HandlerResultMember::NextCursor => Some(Self::NextCursor),
            HandlerResultMember::PreviousCursor => Some(Self::PreviousCursor),
            HandlerResultMember::NextSince => Some(Self::NextSince),
            HandlerResultMember::Total => Some(Self::Total),
            HandlerResultMember::More => Some(Self::More),
            HandlerResultMember::Complete => Some(Self::Complete),
            HandlerResultMember::Unknown(_) => None,
        }
    }

    /// The field of the page struct, and of the runtime's `PageFacts`.
    const fn field(self) -> &'static str {
        match self {
            Self::NextCursor => "next_cursor",
            Self::PreviousCursor => "previous_cursor",
            Self::NextSince => "next_since",
            Self::Total => "total",
            Self::More => "more",
            Self::Complete => "complete",
        }
    }

    const fn type_text(self) -> &'static str {
        match self {
            Self::NextCursor | Self::PreviousCursor => "Option<String>",
            Self::NextSince => "String",
            Self::Total => "u64",
            Self::More | Self::Complete => "bool",
        }
    }

    /// The value `PageFacts` takes from the page the handler returned.
    fn value(self) -> String {
        let read = format!("response.body.{}", self.field());

        match self {
            // A cursor is already optional: an absent one is the end of the list.
            Self::NextCursor | Self::PreviousCursor => read,
            Self::NextSince | Self::Total | Self::More | Self::Complete => format!("Some({read})"),
        }
    }
}

/// The page struct of one operation and the table its reply is rendered from.
#[derive(Debug)]
pub(super) struct PageBody {
    pub(super) type_name: String,
    /// The name of its `PageContract` in the `contract` module.
    table: String,
    item_type: String,
    items_are_sensitive: bool,
    facts: Vec<PageFact>,
}

impl OperationsModule<'_> {
    /// The page `response` of `operation` answers; none for a form that is refused.
    pub(super) fn page_body(
        &mut self,
        operation: &Operation,
        outcome: &OperationOutcomeNames,
        response: &Response,
        body: &TypeUse,
        at: &IrLocation,
    ) -> Option<PageBody> {
        let is_the_page =
            page_response(operation).is_some_and(|page| page.status == response.status);

        if !is_the_page {
            self.refusals.waiting(
                "response.page.several",
                "Several page answers in one operation",
                &at.below(&["shape"]),
                Delivery::Consumer,
            );

            return None;
        }

        if operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
            .is_none()
        {
            self.refusals
                .add_at_free_places(vec![refuse_page_without_paging_style(at)]);

            return None;
        }

        let facts = self.page_facts(operation, at)?;
        let item_type = self
            .types
            .type_text(body, &at.below(&["body"]), self.refusals);
        // A name that is missing was refused with the names.
        let table = self.names.table_prefix(operation.id.as_str())?;

        Some(PageBody {
            type_name: outcome.page.clone()?,
            table: format!("{table}_PAGE"),
            item_type,
            items_are_sensitive: is_sensitive(body),
            facts,
        })
    }

    /// What the handler returns beside the items, in the order of the paging style.
    fn page_facts(&mut self, operation: &Operation, at: &IrLocation) -> Option<Vec<PageFact>> {
        let mut refusals = Vec::new();
        let entry = paging_entry(self.ir, operation, at, &mut refusals);

        self.refusals.add_at_free_places(refusals);

        let entry = entry?;
        let style = operation.paging.as_ref()?.style.as_ref()?;
        let members_at = IrLocation::root().below(&["pagings", style.as_str(), "handlerResult"]);
        let mut facts = Vec::with_capacity(entry.handler_result.len());

        for (index, member) in entry.handler_result.iter().enumerate() {
            match PageFact::of(member) {
                // A member the style lists twice is one field.
                Some(fact) if facts.contains(&fact) => {}
                Some(fact) => facts.push(fact),
                None => self
                    .refusals
                    .unknown_value(&members_at.below(&[&index.to_string()]), member.as_str()),
            }
        }

        Some(facts)
    }

    /// Writes the struct the handler returns for the page.
    pub(super) fn page_struct(&mut self, page: &PageBody) {
        let mut items = plain_field(ITEMS_FIELD, format!("Vec<{}>", page.item_type));

        items.is_sensitive = page.items_are_sensitive;

        let mut fields = vec![items];

        for fact in &page.facts {
            fields.push(plain_field(fact.field(), fact.type_text().to_owned()));
        }

        self.writer.blank_line();
        write_struct(&mut self.writer, STRUCT_DERIVES, &page.type_name, &fields);
    }
}

/// Whether the reply of `success`, a page, reads the response the handler returned.
pub(super) fn reads_page(success: &Success<'_>, page: &PageBody, is_restricted: bool) -> bool {
    !is_restricted || !page.facts.is_empty() || !success.headers.is_empty()
}

/// Writes the end of the arm of a page: the facts, the request and the reply the table renders.
pub(super) fn write_page_reply(
    arm: &mut RustWriter,
    page: &PageBody,
    headers: &str,
    is_restricted: bool,
) {
    write_facts(arm, &page.facts);
    arm.block_with_end(
        "let request = PageRequest",
        |fields| {
            for name in ["raw_path", "raw_query", "query"] {
                fields.line(&format!("{name},"));
            }
        },
        "};",
    );
    arm.binding("contract", &format!("&super::contract::{}", page.table));
    arm.blank_line();

    let items = if is_restricted {
        "body".to_owned()
    } else {
        format!("&response.body.{ITEMS_FIELD}")
    };

    arm.call(
        "contract.reply(",
        &[
            headers.to_owned(),
            "&request".to_owned(),
            items,
            "facts".to_owned(),
        ],
        ")",
    );
}

fn write_facts(arm: &mut RustWriter, facts: &[PageFact]) {
    if facts.is_empty() {
        arm.line(&format!("let facts = {DEFAULT_FACTS};"));

        return;
    }

    arm.block_with_end(
        "let facts = PageFacts",
        |fields| {
            for fact in facts {
                fields.struct_field(fact.field(), &fact.value());
            }

            if facts.len() < PAGE_FACTS_MEMBERS {
                fields.line(&format!("..{DEFAULT_FACTS}"));
            }
        },
        "};",
    );
}
