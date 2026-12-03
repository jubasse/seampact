//! How an infinite query builds its next page's request from the page facts the client read
//! (ADR 0021 "Paged lists"): the request member that carries the position, the limit, and the
//! facts that say whether a page follows.

use std::collections::HashSet;

use seampact_ir::{
    ContractIr, Operation, PagingParamPlacement, PagingPosition, PagingRequestRole, PagingRole,
    PagingStyle, Template, TextPart,
};

use crate::paging::{page_body_template, position_role_of, template_slots};

const NEXT_CURSOR_ROLE: &str = "nextCursor";
const NEXT_LINK_ROLE: &str = "next";
const OFFSET_BASE: i64 = 0;
const DEFAULT_PAGE_BASE: i64 = 1;

/// Where a request role sits in the client's request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RequestPlacement {
    /// A query parameter.
    Query,
    /// A request header.
    Header,
}

impl RequestPlacement {
    /// The placement as the front runtime's `RequestMember` writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Query => "query",
            Self::Header => "header",
        }
    }
}

/// A request role's member: a query parameter by its name, or a header by its lower-case key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RequestMember {
    /// Where the role sits.
    pub placement: RequestPlacement,
    /// The query parameter's name, or the header's lower-case key.
    pub key: String,
}

/// A fact that tells a page or an offset list that a page follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NextPageEvidence {
    /// The page says whether more follow.
    More,
    /// The number of pages.
    TotalPages,
    /// The number of items, read with a limit.
    Total,
    /// A `next` link.
    Next,
}

impl NextPageEvidence {
    /// Every fact, in the order the front runtime reads them.
    pub const ALL: [Self; 4] = [Self::More, Self::TotalPages, Self::Total, Self::Next];

    /// The fact as the front runtime names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::More => "more",
            Self::TotalPages => "totalPages",
            Self::Total => "total",
            Self::Next => "next",
        }
    }
}

/// How a page or an offset list positions its pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PagedPosition {
    /// A page number.
    Page,
    /// An item offset.
    Offset,
}

impl PagedPosition {
    /// The position as the front runtime's `NextPageRule` writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Offset => "offset",
        }
    }
}

/// How an infinite query loads the next page of a paged operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextPageRule {
    /// The next cursor the page carries goes into `member`.
    Cursor {
        /// The request member of the cursor.
        member: RequestMember,
    },
    /// The next page number or offset goes into `member`, while the evidence says a page follows.
    Paged {
        /// A page number or an item offset.
        position: PagedPosition,
        /// The request member of the page number or offset.
        member: RequestMember,
        /// The request member of the limit, when the style has one.
        limit: Option<RequestMember>,
        /// The operation's default limit, when it declares one.
        default_limit: Option<i64>,
        /// The first page's number; 0 for an offset.
        base: i64,
        /// The facts that say a page follows, in [`NextPageEvidence::ALL`] order; never empty.
        evidence: Vec<NextPageEvidence>,
    },
}

/// The rule of a paged operation, or why it gets no infinite query.
pub(super) enum NextPageOutcome {
    /// The operation's infinite query follows this rule.
    Ruled(NextPageRule),
    /// The operation keeps its plain query, for this reason.
    Skipped(String),
}

/// The next-page rule of a paged operation's style; the caller checks that the operation has a
/// style.
pub(super) fn next_page_rule_of(ir: &ContractIr, operation: &Operation) -> NextPageOutcome {
    let style_id = operation
        .paging
        .as_ref()
        .and_then(|paging| paging.style.as_ref());
    let style = style_id.and_then(|id| ir.pagings.get(id.as_str()));

    let Some(style) = style else {
        return NextPageOutcome::Skipped(format!(
            "its paging style '{}' is not declared",
            style_id.map_or("", |id| id.as_str())
        ));
    };

    if style.position == PagingPosition::Since {
        return NextPageOutcome::Skipped(
            "its 'since' style resumes from a point in time, with no next page to load".to_owned(),
        );
    }

    let position_role = position_role_of(style);
    let member = position_role.and_then(request_member);

    let (Some(position_role), Some(member)) = (position_role, member) else {
        return NextPageOutcome::Skipped(format!(
            "its style '{}' has no position parameter in the query or a header",
            style.id
        ));
    };

    let roles = response_roles(ir, operation);

    if style.position == PagingPosition::Cursor {
        let next_cursor = roles.contains(NEXT_CURSOR_ROLE)
            || (roles.contains(NEXT_LINK_ROLE) && member.placement == RequestPlacement::Query);

        return if next_cursor {
            NextPageOutcome::Ruled(NextPageRule::Cursor { member })
        } else {
            NextPageOutcome::Skipped(format!(
                "its style '{}' gives no next cursor (no 'nextCursor' and no 'next' link)",
                style.id
            ))
        };
    }

    let Some(position) = paged_position(&style.position) else {
        return NextPageOutcome::Skipped(format!(
            "its style '{}' has the position kind '{}', which this version does not know",
            style.id, style.position
        ));
    };

    let limit = style
        .request
        .iter()
        .find(|role| role.role == PagingRole::Limit)
        .and_then(request_member);
    let default_limit = operation
        .paging
        .as_ref()
        .and_then(|paging| paging.default_limit);
    let knows_limit = limit.is_some() || default_limit.is_some();
    let evidence: Vec<NextPageEvidence> = NextPageEvidence::ALL
        .into_iter()
        .filter(|fact| {
            roles.contains(fact.as_str()) && (*fact != NextPageEvidence::Total || knows_limit)
        })
        .collect();

    if evidence.is_empty() {
        return NextPageOutcome::Skipped(format!(
            "its style '{}' gives no next-page fact ('more', 'totalPages', 'total' with a limit, or a 'next' link)",
            style.id
        ));
    }

    let base = if position == PagedPosition::Offset {
        OFFSET_BASE
    } else {
        position_role.base.unwrap_or(DEFAULT_PAGE_BASE)
    };

    NextPageOutcome::Ruled(NextPageRule::Paged {
        position,
        member,
        limit,
        default_limit,
        base,
        evidence,
    })
}

fn paged_position(position: &PagingPosition) -> Option<PagedPosition> {
    match position {
        PagingPosition::Page => Some(PagedPosition::Page),
        PagingPosition::Offset => Some(PagedPosition::Offset),
        _ => None,
    }
}

fn request_member(role: &PagingRequestRole) -> Option<RequestMember> {
    match role.r#in {
        PagingParamPlacement::Query => Some(RequestMember {
            placement: RequestPlacement::Query,
            key: role.name.clone(),
        }),
        PagingParamPlacement::Header => Some(RequestMember {
            placement: RequestPlacement::Header,
            key: role.name.to_lowercase(),
        }),
        PagingParamPlacement::Unknown(_) => None,
    }
}

fn response_roles(ir: &ContractIr, operation: &Operation) -> HashSet<String> {
    let style: Option<&PagingStyle> = operation
        .paging
        .as_ref()
        .and_then(|paging| paging.style.as_ref())
        .and_then(|id| ir.pagings.get(id.as_str()));
    let body = page_body_template(ir, operation);
    let mut templates: Vec<&Template> = body.into_iter().collect();

    if let Some(style) = style {
        templates.extend(style.response.meta.iter().map(|member| &member.value));
        templates.extend(style.response.headers.iter().map(|header| &header.value));
    }

    let mut roles: HashSet<String> = templates
        .into_iter()
        .flat_map(role_slots)
        .map(str::to_owned)
        .collect();

    if let Some(style) = style {
        roles.extend(
            style
                .response
                .links
                .iter()
                .map(|link| link.role.as_str().to_owned()),
        );
    }

    roles
}

// A text template's slot parts count as role slots, where `template_slots` reads none.
fn role_slots(template: &Template) -> Vec<&str> {
    let Template::Text(text) = template else {
        return template_slots(template);
    };

    text.parts
        .iter()
        .filter_map(|part| match part {
            TextPart::Slot(slot_part) => Some(slot_part.slot.as_str()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_each_fact_once_in_the_runtime_order() {
        let names: Vec<&str> = NextPageEvidence::ALL
            .iter()
            .map(|fact| fact.as_str())
            .collect();

        assert_eq!(names, ["more", "totalPages", "total", "next"]);
    }
}
