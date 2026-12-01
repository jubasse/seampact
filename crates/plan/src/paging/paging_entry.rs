//! The paging entry of a list: where the request carries the position and the limit, and what the
//! handler returns beside the items.

use seampact_ir::{
    ContractIr, Operation, OverLimitPolicy, PagingParamPlacement, PagingParamStyle, PagingPosition,
    PagingRequestRole, PagingRole, PagingStyle,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_inconsistent_ir, refuse_not_generated_yet,
    refuse_unknown_value_at,
};

use super::page_body::{page_body, page_header_template, page_template};
use super::{PageLink, PagingEntry};
use crate::bodies::absent_rendering;
use crate::refusal_code;

const DEFAULT_PAGE_BASE: i64 = 1;

/// The paging entry of a paged list, `None` for an unpaged one or a style the boundary cannot
/// render; what the boundary cannot render is pushed on `refusals`.
///
/// `location` is the operation's.
#[must_use]
pub fn paging_entry(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<PagingEntry> {
    let paging = operation.paging.as_ref()?;

    // `paging: none` has no style: the list answers a bare array and takes no cursor or limit.
    let style_id = paging.style.as_ref()?;

    let Some(style) = ir.pagings.get(style_id.as_str()) else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::PAGING_STYLE_UNRESOLVED,
            &format!("The paging style '{style_id}' is not declared"),
            &location.below(&["paging", "style"]),
        ));

        return None;
    };

    let style_location = IrLocation::root().below(&["pagings", style.id.as_str()]);
    let Some(position_role) = position_role_of(style) else {
        refusals.push(refuse_unknown_value_at(
            &style_location.below(&["position"]),
            style.position.as_str(),
        ));

        return None;
    };
    let limit = style
        .request
        .iter()
        .find(|role| role.role == PagingRole::Limit);
    let before = style
        .request
        .iter()
        .find(|role| role.role == PagingRole::Before);

    refuse_request_roles(style, &style_location, refusals);

    if !matches!(
        style.position,
        PagingPosition::Cursor | PagingPosition::Since
    ) && paging.default_limit.is_none()
    {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::PAGING_DEFAULT_LIMIT_MISSING,
            &format!("The {} list has no default limit", style.position),
            &location.below(&["paging"]),
        ));
    }

    if let OverLimitPolicy::Unknown(unknown) = &paging.over_limit {
        refusals.push(refuse_unknown_value_at(
            &location.below(&["paging", "overLimit"]),
            unknown.as_str(),
        ));
    }

    let body = page_body(ir, operation, style, refusals);
    let response_location = style_location.below(&["response"]);
    let absent = absent_rendering(&style.absent, &style_location.below(&["absent"]), refusals);
    let meta = style
        .response
        .meta
        .iter()
        .enumerate()
        .map(|(index, member)| {
            page_template(
                style,
                &member.name,
                &member.value,
                &response_location.below_index("meta", index),
                refusals,
            )
        })
        .collect();
    let headers = style
        .response
        .headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            page_header_template(
                style,
                header,
                &response_location.below_index("headers", index),
                refusals,
            )
        })
        .collect();

    Some(PagingEntry {
        position: style.position.clone(),
        position_param: position_role.name.clone(),
        before_param: before.map(|role| role.name.clone()),
        base: position_role.base.unwrap_or(DEFAULT_PAGE_BASE),
        limit_param: limit.map(|role| role.name.clone()),
        default_limit: paging.default_limit,
        clamped_limit: match paging.over_limit {
            OverLimitPolicy::Clamp => paging.max_limit,
            _ => None,
        },
        handler_result: style.handler_result.clone(),
        absent,
        body,
        meta,
        headers,
        links: page_links(style),
    })
}

fn page_links(style: &PagingStyle) -> Vec<PageLink> {
    style
        .response
        .links
        .iter()
        .map(|link| PageLink {
            rel: link.rel.clone(),
            role: link.role.clone(),
        })
        .collect()
}

/// The request role that carries the position of `style`: the role of its kind, and for a cursor
/// kind the `after` role when there is no `cursor` role; `None` for a position this compiler does
/// not know.
#[must_use]
pub fn position_role_of(style: &PagingStyle) -> Option<&PagingRequestRole> {
    let role_name = match style.position {
        PagingPosition::Cursor => PagingRole::Cursor,
        PagingPosition::Page => PagingRole::Page,
        PagingPosition::Offset => PagingRole::Offset,
        PagingPosition::Since => PagingRole::Since,
        PagingPosition::Unknown(_) => return None,
    };
    let role = style
        .request
        .iter()
        .find(|candidate| candidate.role == role_name);

    if role.is_some() || style.position != PagingPosition::Cursor {
        return role;
    }

    style
        .request
        .iter()
        .find(|candidate| candidate.role == PagingRole::After)
}

fn refuse_request_roles(
    style: &PagingStyle,
    style_location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    for (index, role) in style.request.iter().enumerate() {
        let role_location = style_location.below_index("request", index);

        if role.r#in != PagingParamPlacement::Query {
            let form = if role.role == PagingRole::Sort {
                NotGeneratedForm::PagingSortIn
            } else {
                NotGeneratedForm::PagingRequestIn
            };

            refusals.push(refuse_not_generated_yet(
                form,
                &format!("A paging '{}' role in '{}'", role.role, role.r#in),
                &role_location,
            ));
        }

        let sort_style = role.style.clone().unwrap_or(PagingParamStyle::Signed);

        if role.role == PagingRole::Sort && sort_style != PagingParamStyle::Signed {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::PagingSortStyle,
                &format!("The sort style '{sort_style}'"),
                &role_location.below(&["style"]),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::{HandlerResultMember, UrlRole};
    use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
    use serde_json::json;

    use super::*;
    use crate::bodies::{AbsentRendering, NamedRuntimeTemplate, RuntimeTemplate};
    use crate::test_support::reference_ir;

    fn paging_ir() -> TestResult<ContractIr> {
        reference_ir_with("tasksPaging", |_| Ok(()))
    }

    fn entry_of(
        ir: &ContractIr,
        operation_id: &str,
    ) -> TestResult<(Option<PagingEntry>, Vec<Refusal>)> {
        let (index, operation) = ir
            .operations
            .iter()
            .enumerate()
            .find(|(_, operation)| operation.id.as_str() == operation_id)
            .ok_or("no such operation")?;
        let location = IrLocation::operation_location(index, operation.id.clone());
        let mut refusals = Vec::new();

        let entry = paging_entry(ir, operation, &location, &mut refusals);

        Ok((entry, refusals))
    }

    fn slot_template(name: &str) -> RuntimeTemplate {
        RuntimeTemplate::Slot {
            slot: seampact_ir::Slot::new(name.to_owned()),
            path: Vec::new(),
        }
    }

    fn named(name: &str, value: RuntimeTemplate) -> NamedRuntimeTemplate {
        NamedRuntimeTemplate {
            name: name.to_owned(),
            value,
        }
    }

    fn codes(refusals: &[Refusal]) -> Vec<&str> {
        refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect()
    }

    #[test]
    fn plans_a_page_style_with_its_clamped_limit_and_response_body() -> TestResult {
        let (entry, refusals) = entry_of(&paging_ir()?, "listCapped")?;

        assert_eq!(refusals, []);
        assert_eq!(
            entry,
            Some(PagingEntry {
                position: PagingPosition::Page,
                position_param: "page".to_owned(),
                before_param: None,
                base: 1,
                limit_param: Some("limit".to_owned()),
                default_limit: Some(10),
                clamped_limit: Some(10),
                handler_result: vec![HandlerResultMember::More],
                absent: AbsentRendering::Omit,
                body: RuntimeTemplate::Object {
                    members: vec![
                        named("data", slot_template("items")),
                        named("has_more", slot_template("more")),
                        named("limit", slot_template("limit")),
                    ],
                },
                meta: Vec::new(),
                headers: Vec::new(),
                links: Vec::new(),
            })
        );

        Ok(())
    }

    #[test]
    fn a_cursor_style_without_a_cursor_role_reads_its_position_from_the_after_role() -> TestResult {
        let ir = paging_ir()?;

        let (entry, refusals) = entry_of(&ir, "listNotes")?;

        let entry = entry.ok_or("no entry")?;
        assert_eq!(refusals, []);
        assert_eq!(entry.position_param, "starting_after");
        assert_eq!(entry.before_param.as_deref(), Some("ending_before"));
        assert_eq!(entry.clamped_limit, None);
        assert_eq!(
            entry.body,
            RuntimeTemplate::Object {
                members: vec![
                    named(
                        "object",
                        RuntimeTemplate::Literal {
                            value: seampact_json::JsonValue::text("list")
                        }
                    ),
                    named("data", slot_template("items")),
                    named("has_more", slot_template("more")),
                    named("url", slot_template("path")),
                ]
            }
        );

        Ok(())
    }

    #[test]
    fn a_position_role_is_found_by_its_kind_and_a_missing_one_is_none() -> TestResult {
        let ir = paging_ir()?;
        let Some(stripe) = ir.pagings.get("stripeList") else {
            return Err("no stripeList style".into());
        };
        let Some(changes) = ir.pagings.get("changes") else {
            return Err("no changes style".into());
        };

        assert_eq!(
            position_role_of(stripe).map(|role| role.name.as_str()),
            Some("starting_after")
        );
        assert_eq!(
            position_role_of(changes).map(|role| role.name.as_str()),
            Some("since")
        );

        let mut without_roles = stripe.clone();

        without_roles.request.clear();

        assert_eq!(position_role_of(&without_roles), None);

        Ok(())
    }

    #[test]
    fn a_position_role_base_replaces_the_default_first_page() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            document["pagings"]["cappedPages"]["request"][0]["base"] = json!(0);

            Ok(())
        })?;

        let (entry, _) = entry_of(&ir, "listCapped")?;

        assert_eq!(entry.map(|entry| entry.base), Some(0));

        Ok(())
    }

    #[test]
    fn a_since_list_plans_without_a_default_limit_and_keeps_its_handler_result() -> TestResult {
        let (entry, refusals) = entry_of(&paging_ir()?, "listChanges")?;

        assert_eq!(refusals, []);
        assert_eq!(
            entry.map(|entry| entry.handler_result),
            Some(vec![
                HandlerResultMember::Complete,
                HandlerResultMember::NextSince
            ])
        );

        Ok(())
    }

    #[test]
    fn links_are_planned_in_the_style_order_from_their_url_role() -> TestResult {
        let ir = reference_ir_with("tasksSplitSort", |_| Ok(()))?;

        let (entry, refusals) = entry_of(&ir, "listNotes")?;

        let links: Vec<(String, UrlRole)> = entry
            .ok_or("no entry")?
            .links
            .into_iter()
            .map(|link| (link.rel, link.role))
            .collect();
        assert_eq!(codes(&refusals), ["paging.sort.style.unsupported"]);
        assert_eq!(
            links,
            [
                ("next".to_owned(), UrlRole::Next),
                ("prev".to_owned(), UrlRole::Previous),
                ("first".to_owned(), UrlRole::First),
                ("last".to_owned(), UrlRole::Last),
            ]
        );

        Ok(())
    }

    #[test]
    fn an_unpaged_operation_has_no_entry_and_no_refusal() -> TestResult {
        let ir = reference_ir();

        let (entry, refusals) = entry_of(&ir, "getTask")?;

        assert_eq!(entry, None);
        assert_eq!(refusals, []);

        Ok(())
    }

    #[test]
    fn a_paging_none_list_has_no_entry() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            document["operations"][0]["paging"]
                .as_object_mut()
                .ok_or("no paging")?
                .remove("style");

            Ok(())
        })?;

        let (entry, refusals) = entry_of(&ir, "listCapped")?;

        assert_eq!(entry, None);
        assert_eq!(refusals, []);

        Ok(())
    }

    #[test]
    fn an_undeclared_style_is_an_inconsistent_ir_at_the_operation() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            document["operations"][0]["paging"]["style"] = json!("nowhere");

            Ok(())
        })?;

        let (entry, refusals) = entry_of(&ir, "listCapped")?;

        assert_eq!(entry, None);
        assert_eq!(codes(&refusals), ["paging.style.unresolved"]);
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/operations/0/paging/style")
        );
        assert!(
            refusals[0]
                .message
                .starts_with("The paging style 'nowhere' is not declared")
        );

        Ok(())
    }

    #[test]
    fn a_position_this_compiler_does_not_know_is_refused_as_an_unknown_value() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            document["pagings"]["cappedPages"]["position"] = json!("keyset");

            Ok(())
        })?;

        let (entry, refusals) = entry_of(&ir, "listCapped")?;

        assert_eq!(entry, None);
        assert_eq!(codes(&refusals), ["ir.value.unknown"]);
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/pagings/cappedPages/position")
        );

        Ok(())
    }

    #[test]
    fn the_refusals_come_in_the_typescript_walk_order() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            let style = json_at_mut(document, "/pagings/cappedPages")?;

            style["request"] = json!([
                { "role": "page", "in": "query", "name": "page" },
                { "role": "sort", "in": "header", "name": "sort", "style": "pair" },
                { "role": "limit", "in": "header", "name": "limit" },
            ]);
            style["absent"] = json!("empty");

            let paging = json_at_mut(document, "/operations/0/paging")?;

            paging["overLimit"] = json!("wrap");
            paging
                .as_object_mut()
                .ok_or("no paging")?
                .remove("defaultLimit");

            Ok(())
        })?;

        let (entry, refusals) = entry_of(&ir, "listCapped")?;

        assert_eq!(entry.map(|entry| entry.absent), Some(AbsentRendering::Omit));
        assert_eq!(
            codes(&refusals),
            [
                "paging.sort.in.unsupported",
                "paging.sort.style.unsupported",
                "paging.request.in.unsupported",
                "paging.defaultLimit.missing",
                "ir.value.unknown",
                "ir.value.unknown",
            ]
        );
        assert_eq!(
            refusals[0].message,
            "A paging 'sort' role in 'header' is not generated yet."
        );
        assert_eq!(
            refusals[1].member.as_deref(),
            Some("/pagings/cappedPages/request/1/style")
        );
        assert_eq!(
            refusals[3].message,
            "The page list has no default limit in operation 'listCapped' at /operations/0/paging."
        );
        assert_eq!(
            refusals[4].member.as_deref(),
            Some("/operations/0/paging/overLimit")
        );
        assert_eq!(
            refusals[5].member.as_deref(),
            Some("/pagings/cappedPages/absent")
        );

        Ok(())
    }

    #[test]
    fn a_page_header_and_meta_member_are_planned_and_their_unrendered_slots_refused() -> TestResult
    {
        let ir = reference_ir_with("tasksPaging", |document| {
            let response = json_at_mut(document, "/pagings/cappedPages/response")?;

            response["headers"] = json!([
                { "name": "X-Total", "value": { "kind": "slot", "slot": "total", "path": [] } },
                { "name": "X-Items", "value": { "kind": "slot", "slot": "items", "path": [] } },
                { "name": "X-First", "value": { "kind": "slot", "slot": "items", "path": ["0"] } },
            ]);
            response["meta"] = json!([
                { "name": "page", "value": { "kind": "slot", "slot": "page", "path": [] } },
                { "name": "owner", "value": { "kind": "slot", "slot": "resource", "path": [] } },
            ]);

            Ok(())
        })?;

        let (entry, refusals) = entry_of(&ir, "listCapped")?;

        let entry = entry.ok_or("no entry")?;
        assert_eq!(
            entry.headers,
            [
                named("X-Total", slot_template("total")),
                named("X-Items", slot_template("items")),
                named(
                    "X-First",
                    RuntimeTemplate::Slot {
                        slot: seampact_ir::Slot::new("items".to_owned()),
                        path: vec!["0".to_owned()],
                    }
                ),
            ]
        );
        assert_eq!(entry.meta.len(), 2);
        assert_eq!(
            codes(&refusals),
            [
                "paging.response.slot.unsupported",
                "paging.response.header.unsupported"
            ]
        );
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/pagings/cappedPages/response/meta/1/value")
        );
        assert!(
            refusals[0]
                .message
                .starts_with("The page slots '$resource' of the paging style 'cappedPages'")
        );
        assert_eq!(
            refusals[1].member.as_deref(),
            Some("/pagings/cappedPages/response/headers/1/value")
        );
        assert!(refusals[1].message.starts_with(
            "The header 'X-Items' of the paging style 'cappedPages', written from an object or an array,"
        ));

        Ok(())
    }

    #[test]
    fn an_offset_style_refuses_the_page_slot_it_has_no_base_for() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            let style = json_at_mut(document, "/pagings/cappedPages")?;

            style["position"] = json!("offset");
            style["request"][0] = json!({ "role": "offset", "in": "query", "name": "offset" });
            style["response"]["body"] = json!({
                "kind": "object",
                "members": [
                    { "name": { "kind": "text", "text": "data" }, "value": { "kind": "slot", "slot": "items", "path": [] } },
                    { "name": { "kind": "text", "text": "page" }, "value": { "kind": "slot", "slot": "page", "path": [] } },
                    { "name": { "kind": "text", "text": "again" }, "value": { "kind": "slot", "slot": "page", "path": [] } },
                    { "name": { "kind": "text", "text": "kept" }, "value": { "kind": "slot", "slot": "offset", "path": [] } },
                    { "name": { "kind": "text", "text": "gone" }, "value": { "kind": "slot", "slot": "resource", "path": [] } },
                ],
            });

            Ok(())
        })?;

        let (_, refusals) = entry_of(&ir, "listCapped")?;

        assert_eq!(codes(&refusals), ["paging.response.slot.unsupported"]);
        assert!(
            refusals[0].message.starts_with(
                "The page slots '$page', '$resource' of the paging style 'cappedPages'"
            )
        );

        Ok(())
    }

    #[test]
    fn a_page_body_that_is_not_declared_falls_back_to_the_items_slot() -> TestResult {
        let ir = reference_ir_with("tasksPaging", |document| {
            document["operations"][0]["format"] = json!("missing");
            document["pagings"]["cappedPages"]["response"]
                .as_object_mut()
                .ok_or("no response")?
                .remove("body");

            Ok(())
        })?;

        let (entry, refusals) = entry_of(&ir, "listCapped")?;

        assert_eq!(entry.map(|entry| entry.body), Some(slot_template("items")));
        assert_eq!(codes(&refusals), ["format.unresolved"]);
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/formats/missing/success/page/body")
        );

        Ok(())
    }
}
