//! The page a list answers: the struct its handler returns as the body, with the facts its paging style asks.

use seampact_code_model::rights_of_response;
use seampact_ir::{HandlerResultMember, Operation, Response, TypeUse};
use seampact_plan::paging::paging_entry;
use seampact_plan::refuse_page_without_paging_style;
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use super::OperationsModule;
use super::results::RESPONSE;
use crate::go_value::one_line_value;
use crate::operation_names::page_response;
use crate::redaction::MemberDisplay;
use crate::struct_member::StructMember;

const FACTS_TYPE: &str = "*seampact.PageFacts";

/// The field of a page that holds its items.
pub(super) const ITEMS_FIELD: &str = "Items";

/// What a handler returns beside the items of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
            Self::NextCursor => "NextCursor",
            Self::PreviousCursor => "PreviousCursor",
            Self::NextSince => "NextSince",
            Self::Total => "Total",
            Self::More => "More",
            Self::Complete => "Complete",
        }
    }

    /// The key of the fact in a log.
    const fn log_key(self) -> &'static str {
        match self {
            Self::NextCursor => "nextCursor",
            Self::PreviousCursor => "previousCursor",
            Self::NextSince => "nextSince",
            Self::Total => "total",
            Self::More => "more",
            Self::Complete => "complete",
        }
    }

    /// The value the runtime takes from the page held by `body`.
    fn value(self, body: &str) -> String {
        let read = format!("{body}.{}", self.field());

        match self {
            Self::NextCursor | Self::PreviousCursor | Self::NextSince => read,
            Self::Total | Self::More | Self::Complete => format!("&{read}"),
        }
    }

    /// An absent cursor or instant ends the list, so these are pointers; a count or a flag is always there.
    const fn type_text(self) -> &'static str {
        match self {
            Self::NextCursor | Self::PreviousCursor | Self::NextSince => "*string",
            Self::Total => "uint64",
            Self::More | Self::Complete => "bool",
        }
    }
}

impl<'run> OperationsModule<'_, 'run> {
    /// Whether the page `response` of `operation` answers, at `at`, is written; a form that is not is refused by name.
    pub(super) fn is_written_page(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
    ) -> bool {
        let is_the_page =
            page_response(operation).is_some_and(|(_, page)| page.status == response.status);

        if !is_the_page {
            self.refusals.waiting(
                "response.page.several",
                "Several page answers in one operation",
                &at.below(&["shape"]),
                Delivery::Consumer,
            );

            return false;
        }

        if operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
            .is_none()
        {
            self.refusals
                .add_at_free_places(vec![refuse_page_without_paging_style(at)]);

            return false;
        }

        let is_restricted = rights_of_response(operation, response).next().is_some();
        let is_tagged = operation.cache.as_ref().is_some_and(|cache| cache.etag);

        if is_restricted {
            self.refusals.waiting(
                "response.page.restricted",
                "A page whose items hold a member that asks a right",
                at,
                Delivery::LaterRelease,
            );
        }

        // The runtime writes a page without a tag.
        if is_tagged {
            self.refusals.waiting(
                "response.page.etag",
                "An entity tag on a page",
                &at.below(&["body"]),
                Delivery::Consumer,
            );
        }

        !is_restricted && !is_tagged
    }

    /// Writes the method `method` of the success `type_name` of a paged operation, which gives the facts of its page;
    /// nil for a success that is no page.
    pub(super) fn facts_method(
        &mut self,
        type_name: &str,
        method: &str,
        body: &str,
        facts: Option<&[PageFact]>,
    ) {
        let receiver = match facts {
            Some([_, ..]) => format!("{RESPONSE} {type_name}"),
            Some([]) | None => type_name.to_owned(),
        };
        let value = facts.map_or_else(
            || "nil".to_owned(),
            |facts| {
                let entries: Vec<(String, String)> = facts
                    .iter()
                    .map(|fact| (fact.field().to_owned(), fact.value(body)))
                    .collect();

                format!("&{}", one_line_value("seampact.PageFacts", &entries))
            },
        );

        self.writer.blank_line();
        self.writer.block(
            &format!("func ({receiver}) {method}() {FACTS_TYPE}"),
            |block| block.line(&format!("return {value}")),
        );
    }

    /// Writes the struct `type_name` of the page of `operation`, whose items are `item`, of the Go type `item_type`; none
    /// for a paging style that is refused. The response is at `at`. Gives the facts of the page.
    pub(super) fn page_struct(
        &mut self,
        operation: &Operation,
        type_name: &str,
        item: &'run TypeUse,
        item_type: &str,
        at: &IrLocation,
    ) -> Option<Vec<PageFact>> {
        let facts = self.page_facts(operation, at)?;
        let mut members = vec![StructMember::holding(
            ITEMS_FIELD,
            format!("[]{item_type}"),
            item,
            &self.sensitive,
        )];

        for fact in &facts {
            let mut member = StructMember::new(
                fact.field(),
                fact.type_text().to_owned(),
                MemberDisplay::Value,
            );

            fact.log_key().clone_into(&mut member.printed.log_key);
            members.push(member);
        }

        let comment = format!(
            "// {type_name} is a page of {}: its items and what its paging style asks beside them.",
            operation.id
        );

        self.structure(type_name, &[comment], members);

        Some(facts)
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
}
