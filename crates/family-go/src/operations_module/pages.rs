//! The page a list answers: the struct its handler returns as the body, with the facts its paging style asks.

use seampact_ir::{HandlerResultMember, Operation, TypeUse};
use seampact_plan::paging::paging_entry;
use seampact_target::IrLocation;

use super::OperationsModule;
use crate::redaction::MemberDisplay;
use crate::struct_member::StructMember;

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
