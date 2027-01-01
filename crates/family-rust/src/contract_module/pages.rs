//! The table of a page: where the request carries its position, and what the paging style writes.

use seampact_ir::{Operation, PagingPosition, UrlRole};
use seampact_json::JsonValue;
use seampact_naming::is_http_token;
use seampact_plan::JSON_MEDIA_TYPE;
use seampact_plan::bodies::{AbsentRendering, NamedRuntimeTemplate, RuntimeTemplate};
use seampact_plan::paging::{PagingEntry, paging_entry};
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use super::templates::{runtime_template_expression, template_member, text_value};
use super::{Addition, ContractModule, Table};
use crate::rust_expression::Expression;
use crate::rust_names::page_response;

/// The runtime names of a page table, imported only by an api that has one.
pub(super) const PAGE_IMPORT: &str =
    "use ::seampact_runtime::{PageContract, PageHeader, PageLink, PagePosition, UrlRole};";

/// The number of the first page a `PageContract` starts from.
const RUNTIME_PAGE_BASE: i64 = 1;
/// The fix of a header of a paging style that no reply can carry.
const STYLE_HEADER_FIX: &str = "Ask the user first: correct the header in the paging style, or remove the operations that use the style from `operations`.";

impl ContractModule<'_> {
    /// Writes the table of the page of `operation`, none when it answers no page.
    pub(super) fn page(&mut self, operation: &Operation, prefix: &str, at: &IrLocation) {
        let Some(response) = page_response(operation) else {
            return;
        };
        let mut refusals = Vec::new();
        let entry = paging_entry(self.ir, operation, at, &mut refusals);

        self.refusals.add_at_free_places(refusals);

        // A page without a style is refused with the operation's successes.
        let (Some(entry), Some(style)) = (
            entry,
            operation
                .paging
                .as_ref()
                .and_then(|paging| paging.style.as_ref()),
        ) else {
            return;
        };
        let style_at = IrLocation::root().below(&["pagings", style.as_str()]);
        let response_at = style_at.below(&["response"]);
        let Some(position) = position_name(&entry.position) else {
            return;
        };
        let media = response.media.as_deref().unwrap_or(JSON_MEDIA_TYPE);
        let absent = match entry.absent {
            AbsentRendering::Omit => "AbsentMember::Omitted",
            AbsentRendering::Null => "AbsentMember::Null",
        };
        let body =
            runtime_template_expression(&entry.body, &response_at.below(&["body"]), self.refusals);
        let value = Expression::call(
            "PageContract::new",
            vec![
                Expression::text(response.status.to_string()),
                text_value(media),
                Expression::text(position),
                text_value(&entry.position_param),
                body,
                Expression::text(absent),
            ],
        );
        let additions = self.page_additions(&entry, &response_at);

        self.table(&Table {
            name: format!("{prefix}_PAGE"),
            type_name: "PageContract",
            variable: "page",
            value,
            additions,
        });
    }

    /// What the paging style declares beside the position and the body.
    fn page_additions(&mut self, entry: &PagingEntry, response_at: &IrLocation) -> Vec<Addition> {
        let mut additions = Vec::new();
        let mut add = |method, argument| additions.push(Addition { method, argument });

        if let Some(before_param) = &entry.before_param {
            add("with_before_param", text_value(before_param));
        }

        if entry.base != RUNTIME_PAGE_BASE {
            add("numbered_from", Expression::text(entry.base.to_string()));
        }

        if let Some(limit_param) = &entry.limit_param {
            add("with_limit_param", text_value(limit_param));
        }

        if let Some(default_limit) = entry.default_limit {
            add(
                "with_default_limit",
                Expression::text(default_limit.to_string()),
            );
        }

        if !entry.meta.is_empty() {
            let meta = entry
                .meta
                .iter()
                .enumerate()
                .map(|(index, member)| {
                    let member_at = response_at.below_index("meta", index);

                    template_member(member, &member_at, self.refusals)
                })
                .collect();

            add("with_meta", Expression::borrowed_array(meta));
        }

        if !entry.headers.is_empty() {
            let headers = entry
                .headers
                .iter()
                .enumerate()
                .map(|(index, header)| {
                    let header_at = response_at.below_index("headers", index);

                    refuse_unsendable_header(header, &header_at, self.refusals);

                    let value_at = header_at.below(&["value"]);
                    let value =
                        runtime_template_expression(&header.value, &value_at, self.refusals);

                    Expression::call("PageHeader::new", vec![text_value(&header.name), value])
                })
                .collect();

            add("with_headers", Expression::borrowed_array(headers));
        }

        let mut links = Vec::with_capacity(entry.links.len());

        for (index, link) in entry.links.iter().enumerate() {
            let Some(role) = url_role_name(&link.role) else {
                let role_at = response_at.below_index("links", index).below(&["role"]);

                self.refusals.unknown_value(&role_at, link.role.as_str());

                continue;
            };

            links.push(Expression::call(
                "PageLink::new",
                vec![text_value(&link.rel), Expression::text(role)],
            ));
        }

        if !links.is_empty() {
            add("with_links", Expression::borrowed_array(links));
        }

        additions
    }
}

/// Refuses a header every request of the list would fail on: a name that is none, or a fixed value with a control
/// character.
fn refuse_unsendable_header(
    header: &NamedRuntimeTemplate,
    at: &IrLocation,
    refusals: &mut Refusals,
) {
    let name = &header.name;

    if !is_http_token(name) {
        refusals.add(
            "paging.header.name.unsupported",
            format!("'{name}' is not an HTTP header name."),
            STYLE_HEADER_FIX,
            &at.below(&["name"]),
        );
    }

    let RuntimeTemplate::Literal {
        value: JsonValue::String(value),
    } = &header.value
    else {
        return;
    };

    if value
        .chars()
        .any(|character| character.is_ascii_control() && character != '\t')
    {
        refusals.add(
            "paging.header.value.unsupported",
            format!("The value of the header '{name}' holds a control character."),
            STYLE_HEADER_FIX,
            &at.below(&["value"]),
        );
    }
}

/// The runtime's name of `position`; none for one the plan already refused.
const fn position_name(position: &PagingPosition) -> Option<&'static str> {
    match position {
        PagingPosition::Page => Some("PagePosition::Page"),
        PagingPosition::Offset => Some("PagePosition::Offset"),
        PagingPosition::Cursor => Some("PagePosition::Cursor"),
        PagingPosition::Since => Some("PagePosition::Since"),
        PagingPosition::Unknown(_) => None,
    }
}

const fn url_role_name(role: &UrlRole) -> Option<&'static str> {
    match role {
        UrlRole::SelfLink => Some("UrlRole::SelfLink"),
        UrlRole::First => Some("UrlRole::First"),
        UrlRole::Previous => Some("UrlRole::Previous"),
        UrlRole::Next => Some("UrlRole::Next"),
        UrlRole::Last => Some("UrlRole::Last"),
        UrlRole::Unknown(_) => None,
    }
}
