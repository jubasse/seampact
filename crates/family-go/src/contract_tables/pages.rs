//! The value of the page of a list: where its request carries its position, and what its paging style writes.

use seampact_ir::{Operation, PagingPosition, PagingStyle, UrlRole};
use seampact_plan::JSON_MEDIA_TYPE;
use seampact_plan::bodies::AbsentRendering;
use seampact_plan::paging::{
    page_body_location, page_body_template, paging_entry, refuse_unsendable_headers,
};
use seampact_target::IrLocation;

use super::ContractTables;
use super::templates::{member_value, template_literal};
use crate::go_literal::string_literal;
use crate::go_value::{keyed_value, one_per_line};
use crate::operation_names::page_response;

impl ContractTables<'_, '_> {
    /// The value of the page `operation` answers; none without a page, and for a paging that is refused.
    pub(super) fn page_contract(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Option<String> {
        let (index, response) = page_response(operation)?;
        let response_at = at.below_index("responses", index);
        let mut refusals = Vec::new();
        let entry = paging_entry(self.ir, operation, &response_at, &mut refusals);

        self.refusals.add_at_free_places(refusals);

        let entry = entry?;
        let style_id = operation.paging.as_ref()?.style.as_ref()?;
        let style = self.ir.pagings.get(style_id.as_str())?;

        refuse_unsendable_headers(&entry, style_id.as_str(), self.refusals);

        let media = response.media.as_deref().unwrap_or(JSON_MEDIA_TYPE);
        let position = match &entry.position {
            PagingPosition::Page => "seampact.PagePositionNumber",
            PagingPosition::Offset => "seampact.PagePositionOffset",
            PagingPosition::Cursor => "seampact.PagePositionCursor",
            PagingPosition::Since => "seampact.PagePositionSince",
            PagingPosition::Unknown(unknown) => {
                let position_at = IrLocation::root().below(&["pagings", style_id.as_str()]);

                self.refusals.unknown_value(&position_at, unknown.as_str());

                return None;
            }
        };
        let mut entries = vec![
            ("Status".to_owned(), response.status.to_string()),
            ("Media".to_owned(), string_literal(media)),
            ("Position".to_owned(), position.to_owned()),
            (
                "PositionParam".to_owned(),
                string_literal(&entry.position_param),
            ),
        ];

        if let Some(before) = &entry.before_param {
            entries.push(("BeforeParam".to_owned(), string_literal(before)));
        }

        // The other positions number no page.
        if entry.position == PagingPosition::Page {
            entries.push(("FirstPage".to_owned(), entry.base.to_string()));
        }

        if let Some(limit) = &entry.limit_param {
            entries.push(("LimitParam".to_owned(), string_literal(limit)));
        }

        if let Some(limit) = entry.default_limit {
            entries.push(("DefaultLimit".to_owned(), limit.to_string()));
        }

        if let Some(limit) = entry.clamped_limit {
            entries.push(("ClampedLimit".to_owned(), limit.to_string()));
        }

        let body = page_body_template(self.ir, operation)?;
        let body_at = page_body_location(self.ir, operation);

        entries.push((
            "Body".to_owned(),
            template_literal(body, &body_at, self.refusals),
        ));

        if entry.absent == AbsentRendering::Null {
            entries.push(("AbsentNull".to_owned(), "true".to_owned()));
        }

        self.style_entries(style, &mut entries);

        let links: Vec<String> = entry
            .links
            .iter()
            .filter_map(|link| {
                let url = self.page_url(&link.role, style)?;

                Some(keyed_value(
                    "",
                    &[
                        ("Relation".to_owned(), string_literal(&link.rel)),
                        ("URL".to_owned(), url.to_owned()),
                    ],
                ))
            })
            .collect();

        if !links.is_empty() {
            entries.push((
                "Links".to_owned(),
                one_per_line("[]seampact.PageLink{", &links, "}"),
            ));
        }

        Some(keyed_value("seampact.PageContract", &entries))
    }

    /// The meta members and the headers of `style`, written from the templates of the contract: the planned ones of a
    /// page drop the slot an object merges.
    fn style_entries(&mut self, style: &PagingStyle, entries: &mut Vec<(String, String)>) {
        let response_at = IrLocation::root().below(&["pagings", style.id.as_str(), "response"]);
        let meta: Vec<String> = style
            .response
            .meta
            .iter()
            .enumerate()
            .map(|(index, member)| {
                let value_at = response_at.below_index("meta", index).below(&["value"]);
                let value = template_literal(&member.value, &value_at, self.refusals);

                member_value(&member.name, value)
            })
            .collect();
        let headers: Vec<String> = style
            .response
            .headers
            .iter()
            .enumerate()
            .map(|(index, header)| {
                let value_at = response_at.below_index("headers", index).below(&["value"]);
                let value = template_literal(&header.value, &value_at, self.refusals);

                keyed_value(
                    "",
                    &[
                        ("Name".to_owned(), string_literal(&header.name)),
                        ("Value".to_owned(), value),
                    ],
                )
            })
            .collect();

        if !meta.is_empty() {
            entries.push((
                "Meta".to_owned(),
                one_per_line("[]seampact.TemplateMember{", &meta, "}"),
            ));
        }

        if !headers.is_empty() {
            entries.push((
                "Headers".to_owned(),
                one_per_line("[]seampact.PageHeader{", &headers, "}"),
            ));
        }
    }

    /// The runtime's name of the page URL of `role`; none for one it does not know, which is refused.
    fn page_url(&mut self, role: &UrlRole, style: &PagingStyle) -> Option<&'static str> {
        match role {
            UrlRole::SelfLink => Some("seampact.PageURLSelf"),
            UrlRole::First => Some("seampact.PageURLFirst"),
            UrlRole::Previous => Some("seampact.PageURLPrevious"),
            UrlRole::Next => Some("seampact.PageURLNext"),
            UrlRole::Last => Some("seampact.PageURLLast"),
            UrlRole::Unknown(unknown) => {
                let links_at =
                    IrLocation::root().below(&["pagings", style.id.as_str(), "response", "links"]);

                self.refusals.unknown_value(&links_at, unknown.as_str());

                None
            }
        }
    }
}
