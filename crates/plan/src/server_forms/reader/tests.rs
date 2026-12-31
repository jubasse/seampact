//! The kept-forms plan on the reference contract and on edits of it: each form a native target
//! generates is collected, each form it does not is refused by name at its member.

// `json!` borrows its values, and the helpers take the ones their callers build in place.
#![expect(
    clippy::needless_pass_by_value,
    reason = "the helpers take the JSON their callers build in place"
)]

use indexmap::IndexMap;
use seampact_target::{Refusal, TargetId};
use seampact_target_testing::{TestResult, json_at_mut, operation_index, reference_ir_with};
use serde_json::{Value, json};

use super::*;
use crate::server_forms::{
    ABSOLUTE_URLS_FIX, ERROR_NO_STORE_FIX, FormArrival, FormRelease, KeptForms, KeptFormsRequest,
    OPERATION_FIX, PendingForm, PrincipalReading, SchemaReading, plan_kept_forms,
    plan_kept_forms_with_reading,
};

const TARGET: TargetId = TargetId::new("test");
const RELEASE: &str = "test-2";

// Every form of `PendingForm`: `match` below fails to compile when the enum grows.
const ALL_PENDING_FORMS: [PendingForm; 25] = [
    PendingForm::AbsoluteUrls,
    PendingForm::SignedAccess,
    PendingForm::Paging,
    PendingForm::PagingParam,
    PendingForm::Idempotency,
    PendingForm::Cache,
    PendingForm::Deadline,
    PendingForm::Relays,
    PendingForm::Throttle,
    PendingForm::RightRequirement,
    PendingForm::RuleRequirement,
    PendingForm::RawBody,
    PendingForm::RetryHeader,
    PendingForm::DerivedResponseHeader,
    PendingForm::Sensitive,
    PendingForm::ErrorNoStore,
    PendingForm::Proofs,
    PendingForm::Opaque,
    PendingForm::Multipart,
    PendingForm::File,
    PendingForm::PageResponse,
    PendingForm::ListResponse,
    PendingForm::BinaryResponse,
    PendingForm::RedirectResponse,
    PendingForm::Union,
];

#[test]
fn every_pending_form_is_listed_for_the_tests() {
    for form in ALL_PENDING_FORMS {
        match form {
            PendingForm::AbsoluteUrls
            | PendingForm::SignedAccess
            | PendingForm::Paging
            | PendingForm::PagingParam
            | PendingForm::Idempotency
            | PendingForm::Cache
            | PendingForm::Deadline
            | PendingForm::Relays
            | PendingForm::Throttle
            | PendingForm::RightRequirement
            | PendingForm::RuleRequirement
            | PendingForm::RawBody
            | PendingForm::RetryHeader
            | PendingForm::DerivedResponseHeader
            | PendingForm::Sensitive
            | PendingForm::ErrorNoStore
            | PendingForm::Proofs
            | PendingForm::Opaque
            | PendingForm::Multipart
            | PendingForm::File
            | PendingForm::PageResponse
            | PendingForm::ListResponse
            | PendingForm::BinaryResponse
            | PendingForm::RedirectResponse
            | PendingForm::Union => {}
        }
    }
}

/// Which operations of the reference contract a plan keeps, in the contract's order.
#[derive(Clone, Copy)]
enum Kept<'ids> {
    All,
    Only(&'ids [&'ids str]),
}

/// How a target answers the pending forms: it generates them all, or brings them in one release.
#[derive(Clone, Copy)]
enum Releases {
    Generated,
    AllIn(&'static str),
}

fn all_forms_in(release: &'static str) -> Vec<FormRelease> {
    ALL_PENDING_FORMS
        .iter()
        .map(|form| FormRelease {
            form: *form,
            arrival: FormArrival::InRelease(release),
        })
        .collect()
}

fn put(document: &mut Value, parent: &str, key: &str, value: Value) -> TestResult {
    json_at_mut(document, parent)?
        .as_object_mut()
        .ok_or("the parent is no object")?
        .insert(key.to_owned(), value);

    Ok(())
}

// The reference contract with only the operations kept. A response header is cleared, so the
// subset a test keeps never refuses an ETag whose writes it dropped.
fn keep(document: &mut Value, kept: Kept<'_>) -> TestResult {
    let Kept::Only(ids) = kept else {
        return clear_response_headers(document);
    };

    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no array")?;

    operations.retain(|operation| {
        operation
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| ids.contains(&id))
    });

    clear_response_headers(document)
}

fn clear_response_headers(document: &mut Value) -> TestResult {
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no array")?;

    for operation in operations {
        let responses = operation
            .get_mut("responses")
            .and_then(Value::as_array_mut)
            .ok_or("an operation has no responses")?;

        for response in responses {
            response["headers"] = json!([]);
        }
    }

    Ok(())
}

fn plan_with(
    kept: Kept<'_>,
    releases: Releases,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Collected<KeptForms>> {
    let ir = reference_ir_with("tasks", |document| {
        keep(document, kept)?;

        edit(document)
    })?;
    let release_rows = match releases {
        Releases::Generated => Vec::new(),
        Releases::AllIn(release) => all_forms_in(release),
    };
    let request = KeptFormsRequest {
        target: TARGET,
        releases: &release_rows,
    };

    Ok(plan_kept_forms(&ir, &request).map_err(|failure| failure.to_string())?)
}

fn plan_only(
    ids: &[&str],
    releases: Releases,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Collected<KeptForms>> {
    plan_with(Kept::Only(ids), releases, edit)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "it stands in for a document edit, which can fail"
)]
fn unedited(_document: &mut Value) -> TestResult {
    Ok(())
}

fn codes_of(collected: &Collected<KeptForms>) -> Vec<&str> {
    collected
        .refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

// The first message of each code, as the 1.x tests read them.
fn first_messages(collected: &Collected<KeptForms>) -> IndexMap<&str, &str> {
    let mut messages = IndexMap::new();

    for refusal in &collected.refusals {
        messages
            .entry(refusal.code.as_str())
            .or_insert(refusal.message.as_str());
    }

    messages
}

fn refusal_of<'plan>(
    collected: &'plan Collected<KeptForms>,
    code: &str,
) -> TestResult<&'plan Refusal> {
    collected
        .refusals
        .iter()
        .find(|refusal| refusal.code == code)
        .ok_or_else(|| format!("no refusal {code}, found {:?}", codes_of(collected)).into())
}

fn assert_refused_at(collected: &Collected<KeptForms>, code: &str, member: &str) -> TestResult {
    let found = collected
        .refusals
        .iter()
        .any(|refusal| refusal.code == code && refusal.member.as_deref() == Some(member));

    if found {
        return Ok(());
    }

    let refused: Vec<(&str, Option<&str>)> = collected
        .refusals
        .iter()
        .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
        .collect();

    Err(format!("no {code} at {member}, found {refused:?}").into())
}

#[test]
fn a_pending_form_the_target_generates_is_not_refused() -> TestResult {
    let collected = plan_only(&["listChannels"], Releases::Generated, unedited)?;

    assert!(collected.refusals.is_empty(), "{:?}", codes_of(&collected));
    assert_eq!(collected.plan.operations.len(), 1);
    assert_eq!(collected.plan.operations[0].index, 0);
    assert_eq!(
        collected.plan.operations[0].operation_id.as_str(),
        "listChannels"
    );

    Ok(())
}

#[test]
fn a_pending_form_is_refused_with_the_release_the_target_names() -> TestResult {
    let collected = plan_only(&["listChannels"], Releases::AllIn("symfony-2"), unedited)?;
    let messages = first_messages(&collected);

    assert!(messages["paging.unsupported"].contains("symfony-2 generates it"));
    assert!(messages["response.shape.unsupported"].contains("symfony-2 generates it"));

    Ok(())
}

#[test]
fn absolute_urls_are_fixed_in_the_conventions_not_the_operations() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::AllIn(RELEASE), |document| {
        put(document, "/api/wire", "urls", json!("absolute"))
    })?;
    let refusal = refusal_of(&collected, "urls.absolute.unsupported")?;

    assert_eq!(refusal.fix, ABSOLUTE_URLS_FIX);
    assert_eq!(refusal.member.as_deref(), Some("/api/wire/urls"));
    assert_eq!(refusal.operation, None);

    Ok(())
}

#[test]
fn a_form_absent_from_the_reference_waits_for_a_consumer_after_one_zero_on_every_target()
-> TestResult {
    let collected = plan_only(&["getTask"], Releases::Generated, |document| {
        put(document, "/operations/0", "upstream", json!(["billing"]))?;
        put(
            document,
            "/operations/0",
            "principalRequires",
            json!([{"field": "verified", "origin": {"layer": "api", "pointer": "/principalRequires/0"}}]),
        )
    })?;
    let messages = first_messages(&collected);

    assert!(messages["upstream.unsupported"].contains("waits for a consumer after 1.0"));
    assert!(messages.contains_key("principalRequires.unsupported"));
    assert_refused_at(&collected, "upstream.unsupported", "/operations/0/upstream")?;

    Ok(())
}

#[test]
fn access_forms_that_one_zero_refuses_are_refused_by_name_on_every_target() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0",
            "bindings",
            json!([{
                "from": {"in": "body", "name": "ownerId"},
                "to": {"in": "principal", "name": "profileId"},
                "origin": {"layer": "api", "pointer": "/bindings/0"},
            }]),
        )?;
        put(
            document,
            "/operations/0/scopes/0",
            "source",
            json!({"in": "resolver"}),
        )?;
        put(
            document,
            "/identities/user",
            "principal",
            json!({"kind": "variants", "variants": {"viewer": "UserPrincipal"}}),
        )
    })?;
    let messages = first_messages(&collected);

    assert!(messages.contains_key("bindings.unsupported"));
    assert!(messages.contains_key("scope.source.unsupported"));
    assert!(messages.contains_key("principal.variants.unsupported"));
    assert_refused_at(
        &collected,
        "principal.variants.unsupported",
        "/identities/user/principal",
    )?;

    Ok(())
}

#[test]
fn a_scope_id_read_from_a_source_other_than_the_path_is_refused_by_name_at_its_source() -> TestResult
{
    let sources = [
        json!({"in": "query", "name": "channelId"}),
        json!({"in": "header", "name": "X-Channel-Id"}),
        json!({"in": "host"}),
        json!({"in": "subdomain"}),
        json!({"in": "principal", "name": "userId"}),
    ];

    for source in sources {
        let collected = plan_only(&["getTask"], Releases::Generated, |document| {
            put(document, "/operations/0/scopes/0", "source", source.clone())
        })?;
        let scope_source: Vec<&Refusal> = collected
            .refusals
            .iter()
            .filter(|refusal| refusal.code.starts_with("scope.source"))
            .collect();

        assert_eq!(scope_source.len(), 1, "the scope source {source}");
        assert_eq!(scope_source[0].code, "scope.source.unsupported");
        assert_eq!(
            scope_source[0].member.as_deref(),
            Some("/operations/0/scopes/0/source")
        );
        assert_eq!(
            scope_source[0].operation.as_ref().map(OperationId::as_str),
            Some("getTask")
        );
    }

    Ok(())
}

fn page_body_writing(members: Value) -> Value {
    json!({"kind": "object", "members": members})
}

fn member(name: &str, value: Value) -> Value {
    json!({"name": {"kind": "text", "text": name}, "value": value})
}

fn slot(name: &str) -> Value {
    json!({"kind": "slot", "slot": name, "path": []})
}

// HAL's page names its `_embedded` member by `$collection`, which the page reply does not fill:
// the boundary would drop it, so the style is refused by name.
#[test]
fn a_page_body_writing_slots_the_page_reply_does_not_fill_is_refused_by_name() -> TestResult {
    let collected = plan_only(&["listTasks", "getTask"], Releases::Generated, |document| {
        let body = page_body_writing(json!([
            {"name": {"kind": "text", "text": "_embedded"}, "value": page_body_writing(json!([
                {"name": {"kind": "slot", "slot": "collection"}, "value": slot("items")},
            ]))},
            member("href", slot("itemSelf")),
        ]));

        put(document, "/pagings/cursor/response", "body", body)
    })?;

    assert!(
        first_messages(&collected)["paging.response.slot.unsupported"]
            .starts_with("The page slots '$collection' of the paging style 'cursor'"),
        "{:?}",
        first_messages(&collected)
    );
    assert_refused_at(
        &collected,
        "paging.response.slot.unsupported",
        "/pagings/cursor/response/body",
    )
}

// The page reply fills `$page` for a page-number style only: an offset style's page number has
// no declared base.
#[test]
fn a_page_number_slot_is_refused_under_an_offset_style_and_rendered_under_a_page_style()
-> TestResult {
    let write_page_number = |position: &'static str| {
        move |document: &mut Value| {
            let body = page_body_writing(json!([
                member("items", slot("items")),
                member("page", slot("page")),
            ]));

            put(document, "/pagings/cursor/response", "body", body)?;
            put(document, "/pagings/cursor", "position", json!(position))
        }
    };

    let offset = plan_only(
        &["listTasks"],
        Releases::Generated,
        write_page_number("offset"),
    )?;
    let page = plan_only(
        &["listTasks"],
        Releases::Generated,
        write_page_number("page"),
    )?;

    assert!(
        first_messages(&offset)["paging.response.slot.unsupported"]
            .starts_with("The page slots '$page' of the paging style 'cursor'")
    );
    assert!(!codes_of(&page).contains(&"paging.response.slot.unsupported"));

    Ok(())
}

#[test]
fn a_query_or_basic_credential_scheme_is_refused_by_name() -> TestResult {
    let schemes = [
        (
            "query",
            json!({"kind": "query", "name": "api_key"}),
            "scheme.query.unsupported",
        ),
        (
            "basic",
            json!({"kind": "basic"}),
            "scheme.basic.unsupported",
        ),
    ];

    for (kind, scheme, code) in schemes {
        let collected = plan_only(&["getTask"], Releases::Generated, |document| {
            let origin = json_at_mut(document, "/schemes/bearer/origin")?.clone();
            let mut replaced = scheme.clone();

            replaced["id"] = json!("bearer");
            replaced["origin"] = origin;

            *json_at_mut(document, "/schemes/bearer")? = replaced;

            Ok(())
        })?;

        assert_eq!(codes_of(&collected), [code]);
        assert!(
            first_messages(&collected)[code].contains(&format!("A '{kind}' credential scheme"))
        );
    }

    Ok(())
}

#[test]
fn a_signature_verified_by_the_application_is_refused_by_name_on_every_target() -> TestResult {
    let collected = plan_only(&["payments"], Releases::Generated, |document| {
        put(
            document,
            "/schemes/stripeSignature",
            "signature",
            json!({"verify": "application", "headers": ["Stripe-Signature"]}),
        )
    })?;

    assert_refused_at(
        &collected,
        "signature.application.unsupported",
        "/schemes/stripeSignature/signature",
    )
}

#[test]
fn a_signature_key_read_from_the_request_and_a_signed_route_are_refused() -> TestResult {
    let collected = plan_only(&["payments"], Releases::AllIn(RELEASE), |document| {
        put(
            document,
            "/schemes/stripeSignature/signature",
            "key",
            json!({"kind": "from", "from": {"in": "header", "name": "X-Key"}}),
        )
    })?;

    assert_refused_at(
        &collected,
        "signature.key.source.unsupported",
        "/schemes/stripeSignature/signature/key",
    )?;
    assert_refused_at(
        &collected,
        "access.signed.unsupported",
        "/operations/0/access",
    )
}

#[test]
fn the_schemas_enums_and_errors_of_the_kept_operations_are_collected() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::Generated, unedited)?;
    let KeptForms {
        objects,
        enums,
        errors,
        ..
    } = &collected.plan;
    let object_ids: Vec<&str> = objects.iter().map(SchemaId::as_str).collect();

    assert!(object_ids.contains(&"Task"));
    assert!(enums.iter().any(|id| id.as_str() == "TaskState"));
    assert_ne!(errors.len(), 0);
    assert!(object_ids.is_sorted(), "{object_ids:?}");
    assert!(errors.is_sorted_by(|left, right| left.as_str() <= right.as_str()));

    Ok(())
}

#[test]
fn the_ids_come_out_in_byte_order_and_once() -> TestResult {
    let collected = plan_with(Kept::All, Releases::Generated, unedited)?;
    let object_ids: Vec<&str> = collected
        .plan
        .objects
        .iter()
        .map(SchemaId::as_str)
        .collect();
    let mut sorted = object_ids.clone();

    sorted.sort_unstable();
    sorted.dedup();

    assert_eq!(object_ids, sorted);

    Ok(())
}

#[test]
fn the_params_schema_of_every_asked_right_and_rule_is_collected() -> TestResult {
    let collected = plan_only(&["assignTask", "purgeTask"], Releases::Generated, unedited)?;
    let object_ids: Vec<&str> = collected
        .plan
        .objects
        .iter()
        .map(SchemaId::as_str)
        .collect();

    assert!(object_ids.contains(&"RolesParams"));
    assert!(object_ids.contains(&"RecentAuthParams"));

    Ok(())
}

#[test]
fn the_extension_values_of_an_asked_right_rule_or_scope_are_refused_once_by_name() -> TestResult {
    let collected = plan_only(
        &["assignTask", "createTask"],
        Releases::Generated,
        |document| {
            for (member, name) in [
                ("rights", "roles"),
                ("rules", "throttle"),
                ("scopes", "channel"),
            ] {
                put(
                    document,
                    &format!("/{member}/{name}"),
                    "extensions",
                    json!({"acme": {"audit": name}}),
                )?;
            }

            Ok(())
        },
    )?;
    let mut extension_refusals: Vec<(&str, &str)> = collected
        .refusals
        .iter()
        .filter(|refusal| refusal.code.ends_with(".extensions.unsupported"))
        .map(|refusal| (refusal.code.as_str(), refusal.message.as_str()))
        .collect();

    extension_refusals.sort_unstable();

    let codes: Vec<&str> = extension_refusals.iter().map(|(code, _)| *code).collect();

    assert_eq!(
        codes,
        [
            "right.extensions.unsupported",
            "rule.extensions.unsupported",
            "scope.extensions.unsupported"
        ]
    );
    assert!(
        extension_refusals[0]
            .1
            .starts_with("An extension value of the right 'roles'")
    );
    assert!(
        extension_refusals[1]
            .1
            .starts_with("An extension value of the rule 'throttle'")
    );
    assert!(
        extension_refusals[2]
            .1
            .starts_with("An extension value of the scope 'channel'")
    );

    Ok(())
}

#[test]
fn the_credential_headers_never_reach_the_handler() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        keep(document, Kept::Only(&["getTasksBatch"]))
    })?;

    assert_ne!(ir.operations[0].params.header.len(), 0);
    assert_eq!(handler_headers(&ir.operations[0]).len(), 0);

    Ok(())
}

fn list_param(name: &str, items: Value, style: &str, explode: bool) -> Value {
    json!({
        "name": name,
        "required": false,
        "type": {"kind": "array", "items": items},
        "wire": {"kind": "list", "style": style, "explode": explode, "brackets": false},
    })
}

fn integer_items() -> Value {
    json!({"kind": "scalar", "type": "integer", "refinements": {}})
}

#[test]
fn a_query_list_of_scalars_or_enums_is_kept_in_either_form_and_a_list_of_objects_is_refused_by_name()
-> TestResult {
    let kept_lists = vec![
        list_param("score", integer_items(), "form", true),
        list_param(
            "state",
            json!({"kind": "enum", "enum": "TaskState"}),
            "form",
            false,
        ),
    ];
    let mut refused_lists = kept_lists.clone();

    refused_lists.push(list_param(
        "archives",
        json!({"kind": "ref", "schema": "ArchiveTask"}),
        "form",
        true,
    ));

    let kept = plan_only(&["getTask"], Releases::Generated, |document| {
        put(document, "/operations/0/params", "query", json!(kept_lists))
    })?;
    let refused = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0/params",
            "query",
            json!(refused_lists),
        )
    })?;

    assert!(kept.refusals.is_empty(), "{:?}", codes_of(&kept));
    assert_eq!(codes_of(&refused), ["param.query.structured.unsupported"]);

    Ok(())
}

#[test]
fn a_query_list_in_a_style_other_than_form_is_refused_by_name() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0/params",
            "query",
            json!([list_param("tags", integer_items(), "spaceDelimited", false)]),
        )
    })?;

    assert_eq!(codes_of(&collected), ["param.query.structured.unsupported"]);

    Ok(())
}

#[test]
fn the_refusal_names_lists_for_a_query_parameter_only() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0/params",
            "query",
            json!([list_param(
                "archives",
                json!({"kind": "ref", "schema": "ArchiveTask"}),
                "form",
                true
            )]),
        )?;
        put(
            document,
            "/operations/0/params",
            "header",
            json!([list_param("X-Scores", integer_items(), "simple", false)]),
        )
    })?;
    let messages = first_messages(&collected);

    assert!(messages["param.query.structured.unsupported"].starts_with(
        "A query parameter that is not a scalar, an enum or a list of them in the form style"
    ));
    assert!(
        messages["param.header.structured.unsupported"]
            .starts_with("A header parameter that is not a scalar or an enum is not")
    );

    Ok(())
}

#[test]
fn a_paging_param_that_is_not_a_scalar_is_a_pending_form_of_its_own() -> TestResult {
    let collected = plan_only(&["listTasks"], Releases::AllIn(RELEASE), unedited)?;

    assert!(codes_of(&collected).contains(&"param.query.structured.unsupported"));
    assert!(collected.refusals.iter().any(|refusal| {
        refusal.code == "param.query.structured.unsupported"
            && refusal
                .message
                .contains(", which paging reads, is not generated")
    }));

    Ok(())
}

// What `a_member_url_slot_needs_a_member_route` edits: the format writes `$self` on an item, and
// the cursor style writes `$itemSelf` on each page item.
fn write_member_urls(document: &mut Value) -> TestResult {
    let item = page_body_writing(json!([
        member("data", slot("payload")),
        member("@id", slot("self")),
    ]));
    let page = page_body_writing(json!([
        member("items", slot("items")),
        member("href", slot("itemSelf")),
    ]));

    put(document, "/formats/bare/success/item", "body", item)?;
    put(document, "/pagings/cursor/response", "body", page)
}

fn member_route_refusals(collected: &Collected<KeptForms>) -> Vec<&Refusal> {
    collected
        .refusals
        .iter()
        .filter(|refusal| refusal.code == "format.self.member-route")
        .collect()
}

#[test]
fn a_page_of_a_collection_with_no_member_route_is_refused() -> TestResult {
    let collected = plan_only(&["listTasks"], Releases::Generated, write_member_urls)?;
    let refused = member_route_refusals(&collected);

    assert_eq!(refused.len(), 1);
    assert!(refused[0].message.contains("'$itemSelf'"));
    assert_eq!(refused[0].member.as_deref(), Some("/operations/0"));
    assert_eq!(
        refused[0].operation.as_ref().map(OperationId::as_str),
        Some("listTasks")
    );

    Ok(())
}

#[test]
fn an_item_of_a_collection_with_no_member_route_is_refused() -> TestResult {
    let collected = plan_only(&["createTask"], Releases::Generated, write_member_urls)?;
    let refused = member_route_refusals(&collected);

    assert_eq!(refused.len(), 1);
    assert!(refused[0].message.contains("'$self'"));
    assert_eq!(
        refused[0].operation.as_ref().map(OperationId::as_str),
        Some("createTask")
    );

    Ok(())
}

#[test]
fn a_list_beside_its_member_route_is_not_refused() -> TestResult {
    let collected = plan_only(
        &["listTasks", "createTask", "getTask"],
        Releases::Generated,
        write_member_urls,
    )?;

    assert!(
        member_route_refusals(&collected).is_empty(),
        "{:?}",
        codes_of(&collected)
    );

    Ok(())
}

#[test]
fn a_list_at_a_path_that_is_not_under_the_members_parent_path_is_refused() -> TestResult {
    let collected = plan_only(&["listTasks", "getTask"], Releases::Generated, |document| {
        write_member_urls(document)?;

        let index = operation_index(document, "listTasks")?;

        put(
            document,
            &format!("/operations/{index}"),
            "path",
            json!("/v1/me/tasks"),
        )
    })?;
    let refused = member_route_refusals(&collected);

    assert_eq!(refused.len(), 1);
    assert_eq!(
        refused[0].operation.as_ref().map(OperationId::as_str),
        Some("listTasks")
    );

    Ok(())
}

#[test]
fn a_list_whose_path_param_is_named_otherwise_than_the_members_is_refused() -> TestResult {
    let collected = plan_only(&["listTasks", "getTask"], Releases::Generated, |document| {
        write_member_urls(document)?;

        let index = operation_index(document, "listTasks")?;

        put(
            document,
            &format!("/operations/{index}"),
            "path",
            json!("/v1/channels/{chan}/tasks"),
        )
    })?;

    assert_eq!(member_route_refusals(&collected).len(), 1);

    Ok(())
}

#[test]
fn an_item_of_a_single_has_no_member_route_to_need() -> TestResult {
    let collected = plan_only(&["getPreferences"], Releases::Generated, write_member_urls)?;

    assert_eq!(member_route_refusals(&collected).len(), 0);

    Ok(())
}

#[test]
fn a_static_path_segment_the_client_sends_percent_encoded_is_refused_at_the_path() -> TestResult {
    let collected = plan_only(&["health"], Releases::Generated, |document| {
        put(document, "/operations/0", "path", json!("/v1/he alth/{id}"))
    })?;
    let refused = refusal_of(&collected, "path.segment.encoded.unsupported")?;

    assert_eq!(collected.refusals.len(), 1);
    assert_eq!(refused.member.as_deref(), Some("/operations/0/path"));
    assert!(refused.message.starts_with(
        "The static path segment 'he alth', which a client sends percent-encoded, is not generated by the test target yet"
    ));
    assert_eq!(
        refused.fix,
        "Use plain ASCII letters, digits and '-' in that path part."
    );

    Ok(())
}

// One refusal per code and place: a second encoded segment of the same path adds none.
#[test]
fn a_control_character_of_a_path_segment_is_printed_escaped_and_a_path_is_refused_once()
-> TestResult {
    let collected = plan_only(&["health"], Releases::Generated, |document| {
        put(document, "/operations/0", "path", json!("/v1/a\u{7}b/c d"))
    })?;

    assert_eq!(collected.refusals.len(), 1);
    assert!(collected.refusals[0].message.contains("'a\\u0007b'"));

    Ok(())
}

#[test]
fn an_open_enum_value_the_target_does_not_know_is_refused_as_unknown() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::Generated, |document| {
        put(document, "/operations/0", "method", json!("trace"))?;
        put(
            document,
            "/operations/0",
            "unknownQuery",
            json!({"policy": "keep"}),
        )?;
        put(document, "/operations/0/access", "kind", json!("secret"))
    })?;

    assert_refused_at(&collected, "ir.value.unknown", "/operations/0/method")?;
    assert_refused_at(
        &collected,
        "ir.value.unknown",
        "/operations/0/unknownQuery/policy",
    )?;
    assert_refused_at(&collected, "ir.value.unknown", "/operations/0/access/kind")?;
    assert_eq!(
        refusal_of(&collected, "ir.value.unknown")?.message,
        "The value 'trace' is not one the test target knows."
    );
    assert_eq!(
        refusal_of(&collected, "ir.value.unknown")?.fix,
        "Update seampact/test to a release that reads this IR, or compile with the matching seampact version."
    );

    Ok(())
}

#[test]
fn a_reference_to_something_the_ir_does_not_declare_is_refused_as_inconsistent() -> TestResult {
    let collected = plan_only(&["createTask"], Releases::Generated, |document| {
        put(document, "/operations/0", "format", json!("ghost"))?;
        put(
            document,
            "/operations/0/access",
            "identity",
            json!("nobody"),
        )?;
        put(
            document,
            "/operations/0/input",
            "schema",
            json!({"kind": "ref", "schema": "Missing"}),
        )?;
        put(
            document,
            "/operations/0/params/path/0",
            "type",
            json!({"kind": "enum", "enum": "MissingEnum"}),
        )?;
        json_at_mut(document, "/operations/0/errors/0")?["code"] = json!("api.ghost");

        Ok(())
    })?;
    let messages = first_messages(&collected);

    assert_eq!(
        messages["format.undeclared"],
        "The format 'ghost' is not declared."
    );
    assert_eq!(
        messages["identity.undeclared"],
        "The identity 'nobody' is not declared."
    );
    assert_eq!(
        messages["schema.undeclared"],
        "The schema 'Missing' is not declared."
    );
    assert_eq!(
        messages["enum.undeclared"],
        "The enum 'MissingEnum' is not declared."
    );
    assert_eq!(
        messages["error.code.undeclared"],
        "The error code 'api.ghost' is not in the errors registry."
    );
    assert_refused_at(&collected, "format.undeclared", "/formats/ghost")?;
    assert_eq!(
        refusal_of(&collected, "format.undeclared")?.fix,
        "Regenerate the IR with seampact: this document is not one it wrote."
    );

    Ok(())
}

#[test]
fn a_form_the_target_brings_in_a_later_release_is_refused_in_each_operation_that_uses_it()
-> TestResult {
    let collected = plan_with(Kept::All, Releases::AllIn(RELEASE), unedited)?;
    let in_release = "is not generated by the test target yet: test-2 generates it.";

    for (code, operation_id) in [
        ("paging.unsupported", "listTasks"),
        ("idempotency.unsupported", "createTask"),
        ("cache.unsupported", "getPreferences"),
        ("deadline.unsupported", "searchTasks"),
        ("requires.right.unsupported", "assignTask"),
        ("requires.rule.unsupported", "purgeTask"),
        ("throttle.unsupported", "createTask"),
        ("access.signed.unsupported", "payments"),
        ("response.shape.unsupported", "listChannels"),
    ] {
        let refusal = collected
            .refusals
            .iter()
            .find(|refusal| {
                refusal.code == code
                    && refusal.operation.as_ref().map(OperationId::as_str) == Some(operation_id)
            })
            .ok_or_else(|| format!("no {code} in {operation_id}: {:?}", codes_of(&collected)))?;

        assert!(
            refusal.message.ends_with(in_release),
            "{code}: {}",
            refusal.message
        );
        assert_eq!(refusal.fix, OPERATION_FIX);
    }

    Ok(())
}

#[test]
fn an_input_body_is_read_by_its_media_raw_body_fields_and_proofs() -> TestResult {
    let media = [
        ("multipart/form-data", "input.multipart.unsupported"),
        (
            "application/x-www-form-urlencoded",
            "input.form.unsupported",
        ),
        ("text/plain", "ir.value.unknown"),
    ];

    for (media, code) in media {
        let collected = plan_only(&["createTask"], Releases::AllIn(RELEASE), |document| {
            put(document, "/operations/0/input", "media", json!(media))
        })?;

        assert_refused_at(&collected, code, "/operations/0/input/media")?;
    }

    let collected = plan_only(&["createTask"], Releases::AllIn(RELEASE), |document| {
        put(document, "/operations/0/input", "rawBody", json!(true))?;
        put(
            document,
            "/operations/0/input",
            "fields",
            json!([{"name": "a", "wire": {"kind": "text"}}]),
        )?;
        put(
            document,
            "/operations/0/input",
            "proofs",
            json!([{
                "name": "otp",
                "schema": {"kind": "scalar", "type": "string", "refinements": {}},
                "derivedFrom": {"derivation": "pack.x.y", "from": []},
            }]),
        )
    })?;

    assert_refused_at(
        &collected,
        "input.rawBody.unsupported",
        "/operations/0/input/rawBody",
    )?;
    assert_refused_at(
        &collected,
        "input.fields.unsupported",
        "/operations/0/input/fields",
    )?;
    assert_refused_at(
        &collected,
        "input.proofs.unsupported",
        "/operations/0/input/proofs/0",
    )?;

    Ok(())
}

#[test]
fn a_response_is_read_by_its_shape_headers_media_and_body() -> TestResult {
    for (shape, code) in [
        ("page", "response.shape.unsupported"),
        ("list", "response.shape.unsupported"),
        ("binary", "response.shape.unsupported"),
        ("redirect", "response.shape.unsupported"),
        ("blob", "ir.value.unknown"),
    ] {
        let collected = plan_only(&["getTask"], Releases::AllIn(RELEASE), |document| {
            put(document, "/operations/0/responses/0", "shape", json!(shape))
        })?;

        assert_refused_at(&collected, code, "/operations/0/responses/0/shape")?;
    }

    let media = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0/responses/0",
            "media",
            json!("text/csv"),
        )
    })?;

    assert_eq!(
        refusal_of(&media, "response.media.unsupported")?.message,
        "A 'text/csv' response body is not generated by the test target yet: no reference contract carries it, so it waits for a consumer after 1.0."
    );
    let json_ld = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0/responses/0",
            "media",
            json!("application/ld+json"),
        )
    })?;

    assert_eq!(codes_of(&json_ld), Vec::<&str>::new());

    Ok(())
}

#[test]
fn a_scalar_is_refused_by_its_format_content_and_sensitivity() -> TestResult {
    for (format, ty, code) in [
        ("int64", "integer", "format.wide.unsupported"),
        ("decimal", "string", "format.wide.unsupported"),
        ("email", "string", "format.string.unsupported"),
        ("uuid", "integer", "format.string.unsupported"),
    ] {
        let collected = plan_only(&["getTask"], Releases::Generated, |document| {
            put(
                document,
                "/operations/0/params/path/0",
                "type",
                json!({"kind": "scalar", "type": ty, "format": format, "refinements": {}}),
            )
        })?;

        assert_refused_at(&collected, code, "/operations/0/params/path/0/type/format")?;
    }

    let supported = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/operations/0/params/path/0",
            "type",
            json!({"kind": "scalar", "type": "string", "format": "date-time", "refinements": {}}),
        )
    })?;
    let sensitive = plan_only(&["getTask"], Releases::AllIn(RELEASE), |document| {
        put(
            document,
            "/operations/0/params/path/0",
            "type",
            json!({"kind": "scalar", "type": "string", "refinements": {}, "sensitive": true,
                "content": {"media": "application/json", "schema": {"kind": "scalar", "type": "string", "refinements": {}}}}),
        )
    })?;

    assert!(supported.refusals.is_empty(), "{:?}", codes_of(&supported));
    assert_refused_at(
        &sensitive,
        "type.sensitive.unsupported",
        "/operations/0/params/path/0/type",
    )?;
    assert_refused_at(
        &sensitive,
        "scalar.content.unsupported",
        "/operations/0/params/path/0/type/content",
    )?;

    Ok(())
}

#[test]
fn an_error_that_forbids_caching_is_fixed_in_the_errors_not_the_operations() -> TestResult {
    let collected = plan_only(&["getTask"], Releases::AllIn(RELEASE), |document| {
        put(document, "/errors/api.not_found", "noStore", json!(true))
    })?;
    let refusal = refusal_of(&collected, "error.noStore.unsupported")?;

    assert_eq!(refusal.fix, ERROR_NO_STORE_FIX);
    assert_eq!(
        refusal.member.as_deref(),
        Some("/errors/api.not_found/noStore")
    );

    Ok(())
}

// A schema the IR declares as another kind, built from an object schema of the contract.
fn schema_of_kind(document: &mut Value, schema_id: &str, kind: &str, extra: Value) -> TestResult {
    let schema = json_at_mut(document, &format!("/schemas/{schema_id}"))?;
    let members = schema.as_object_mut().ok_or("a schema is no object")?;

    members.remove("properties");
    members.insert("kind".to_owned(), json!(kind));
    members.extend(
        extra
            .as_object()
            .ok_or("the extra members are no object")?
            .clone(),
    );

    Ok(())
}

#[test]
fn an_open_enum_a_union_a_map_and_kept_unknown_keys_are_refused_by_name() -> TestResult {
    let collected = plan_only(&["createTask"], Releases::AllIn(RELEASE), |document| {
        put(document, "/enums/TaskState", "fallback", json!("unknown"))?;
        put(
            document,
            "/operations/0/input",
            "schema",
            json!({"kind": "ref", "schema": "CreateTask",
                "unknownKeys": {"policy": "keep", "reason": "x", "origin": {"layer": "api", "pointer": "/x"}}}),
        )?;
        schema_of_kind(
            document,
            "CreateTask",
            "union",
            json!({"tag": {"in": "body", "property": "type"}, "variants": []}),
        )?;
        put(
            document,
            "/operations/0/responses/0",
            "body",
            json!({"kind": "ref", "schema": "Task"}),
        )?;
        schema_of_kind(
            document,
            "Task",
            "map",
            json!({"values": {"kind": "scalar", "type": "string", "refinements": {}}}),
        )
    })?;

    assert_refused_at(
        &collected,
        "unknownKeys.keep.unsupported",
        "/operations/0/input/schema/unknownKeys",
    )?;
    assert_refused_at(
        &collected,
        "schema.union.unsupported",
        "/schemas/CreateTask",
    )?;
    assert_refused_at(&collected, "schema.map.unsupported", "/schemas/Task")
}

// A `Task` response whose `labels` member (a property) or whole body is the map `CreateTask`.
fn plan_a_map_for_target(target: TargetId, as_property: bool) -> TestResult<Collected<KeptForms>> {
    let ir = reference_ir_with("tasks", |document| {
        keep(document, Kept::Only(&["getTask"]))?;
        schema_of_kind(
            document,
            "CreateTask",
            "map",
            json!({"values": {"kind": "scalar", "type": "string", "refinements": {}}}),
        )?;

        if !as_property {
            return put(
                document,
                "/operations/0/responses/0",
                "body",
                json!({"kind": "ref", "schema": "CreateTask"}),
            );
        }

        let mut labels = json_at_mut(document, "/schemas/Task/properties/0")?.clone();

        labels["name"] = json!("labels");
        labels["type"] = json!({"kind": "ref", "schema": "CreateTask"});
        json_at_mut(document, "/schemas/Task/properties")?
            .as_array_mut()
            .ok_or("the properties are no array")?
            .push(labels);

        Ok(())
    })?;
    let request = KeptFormsRequest {
        target,
        releases: &[],
    };

    Ok(plan_kept_forms(&ir, &request)?)
}

#[test]
fn a_target_that_writes_maps_collects_the_map_property_it_reaches() -> TestResult {
    let collected = plan_a_map_for_target(TargetId::new("laravel"), true)?;

    assert_eq!(codes_of(&collected), Vec::<&str>::new());
    assert_eq!(
        collected
            .plan
            .maps
            .iter()
            .map(SchemaId::as_str)
            .collect::<Vec<_>>(),
        ["CreateTask"]
    );

    Ok(())
}

#[test]
fn a_map_outside_an_object_property_is_refused_even_where_maps_are_written() -> TestResult {
    let collected = plan_a_map_for_target(TargetId::new("laravel"), false)?;

    assert_refused_at(&collected, "schema.map.unsupported", "/schemas/CreateTask")?;
    assert_eq!(collected.plan.maps, Vec::<SchemaId>::new());

    Ok(())
}

#[test]
fn a_target_that_does_not_write_maps_refuses_the_map_schema() -> TestResult {
    for target in ["symfony", "api-platform", "spring-boot"] {
        let collected = plan_a_map_for_target(TargetId::new(target), true)?;

        assert_refused_at(&collected, "schema.map.unsupported", "/schemas/CreateTask")?;
        assert!(collected.plan.maps.is_empty(), "target {target}");
    }

    Ok(())
}

#[test]
fn a_target_that_generates_unions_keeps_the_schemas_of_their_variants() -> TestResult {
    let collected = plan_only(&["createTask"], Releases::Generated, |document| {
        schema_of_kind(
            document,
            "CreateTask",
            "union",
            json!({"tag": {"in": "body", "property": "type"}, "variants": [
                {"tag": "draft", "schema": "Draft"},
                {"tag": "again", "schema": "CreateTask"},
            ]}),
        )
    })?;
    let ids =
        |schemas: &[SchemaId]| -> Vec<String> { schemas.iter().map(ToString::to_string).collect() };

    assert_eq!(codes_of(&collected), Vec::<&str>::new());
    assert_eq!(ids(&collected.plan.unions), ["CreateTask"]);
    assert!(ids(&collected.plan.objects).contains(&"Draft".to_owned()));

    Ok(())
}

const JSON_API_MEDIA: &str = "application/vnd.api+json";

fn text_of_slot(name: &str) -> Value {
    json!({"kind": "text", "parts": [{"kind": "slot", "slot": name, "path": []}]})
}

// The JSON:API shapes of `pack-jsonapi`: a resource object for an item and for each element of a
// page, over the `bare` format and the `cursor` style the reference declares.
fn write_resource_objects(document: &mut Value) -> TestResult {
    let resource_object = |id: &str, attributes: &str| {
        page_body_writing(json!([
            member("type", slot("collection")),
            member("id", text_of_slot(id)),
            member("attributes", slot(attributes)),
        ]))
    };

    put(
        document,
        "/formats/bare/success/item",
        "body",
        page_body_writing(json!([member("data", resource_object("id", "fields"))])),
    )?;
    put(
        document,
        "/pagings/cursor/response",
        "body",
        page_body_writing(json!([member(
            "data",
            json!({"kind": "each", "of": "items", "as": resource_object("itemId", "itemFields")})
        )])),
    )?;
    put(
        document,
        "/operations/0/responses/0",
        "media",
        json!(JSON_API_MEDIA),
    )?;

    put(
        document,
        "/operations/1/responses/0",
        "media",
        json!(JSON_API_MEDIA),
    )
}

fn plan_resource_objects_for(target: TargetId) -> TestResult<Collected<KeptForms>> {
    let ir = reference_ir_with("tasks", |document| {
        keep(document, Kept::Only(&["getTask", "listTasks"]))?;

        write_resource_objects(document)
    })?;
    let request = KeptFormsRequest {
        target,
        releases: &[],
    };

    Ok(plan_kept_forms(&ir, &request)?)
}

#[test]
fn a_target_that_writes_the_record_wire_accepts_its_media_envelope_and_page_slots() -> TestResult {
    let collected = plan_resource_objects_for(TargetId::new("laravel"))?;

    assert_eq!(codes_of(&collected), Vec::<&str>::new());

    Ok(())
}

#[test]
fn a_target_that_does_not_write_the_record_wire_refuses_its_media_envelope_and_page_slots()
-> TestResult {
    for target in ["symfony", "api-platform", "spring-boot", "fastapi"] {
        let collected = plan_resource_objects_for(TargetId::new(target))?;
        let messages = first_messages(&collected);

        assert_eq!(
            messages["response.media.unsupported"],
            format!(
                "A '{JSON_API_MEDIA}' response body is not generated by the {target} target yet: no reference contract carries it, so it waits for a consumer after 1.0."
            ),
            "target {target}"
        );
        assert!(
            messages["format.success.envelope.unsupported"].starts_with(
                "A success envelope that does not write `$payload` under named members or merge it"
            ),
            "target {target}"
        );
        assert!(
            messages["paging.response.slot.unsupported"]
                .starts_with("The page slots '$collection', '$itemFields', '$itemId'"),
            "target {target}"
        );
    }

    Ok(())
}

#[test]
fn a_record_wire_envelope_writing_no_payload_or_fields_is_refused_where_it_is_written() -> TestResult
{
    let ir = reference_ir_with("tasks", |document| {
        keep(document, Kept::Only(&["getTask"]))?;
        put(document, "/formats/bare/success/item", "body", slot("id"))
    })?;
    let request = KeptFormsRequest {
        target: TargetId::new("laravel"),
        releases: &[],
    };
    let collected = plan_kept_forms(&ir, &request)?;

    assert_refused_at(
        &collected,
        "format.success.envelope.unsupported",
        "/formats/bare/success/item/body",
    )
}

#[test]
fn a_property_default_and_a_sensitive_property_are_refused_by_name() -> TestResult {
    let collected = plan_only(&["getChannel"], Releases::AllIn(RELEASE), |document| {
        let property = "/schemas/Channel/properties/0";

        put(document, property, "default", json!("x"))?;
        put(document, property, "sensitive", json!(true))
    })?;

    assert_refused_at(
        &collected,
        "property.default.unsupported",
        "/schemas/Channel/properties/0/default",
    )?;
    assert_refused_at(
        &collected,
        "type.sensitive.unsupported",
        "/schemas/Channel/properties/0",
    )
}

#[test]
fn the_formats_are_read_once_and_refused_for_meta_headers_and_envelopes() -> TestResult {
    let collected = plan_only(
        &["getTask", "getChannel"],
        Releases::Generated,
        |document| {
            put(
                document,
                "/formats/bare",
                "meta",
                json!({"requestId": {"fill": "now", "type": {"kind": "scalar", "type": "string", "refinements": {}}}}),
            )?;
            put(
                document,
                "/formats/bare/success/item",
                "headers",
                json!([{"name": "X-A", "value": {"kind": "text", "parts": []}}]),
            )?;
            put(
                document,
                "/formats/bare/success/item",
                "body",
                page_body_writing(json!([
                    member("data", slot("payload")),
                    member("when", slot("clock"))
                ])),
            )
        },
    )?;

    assert_eq!(
        collected
            .refusals
            .iter()
            .filter(|refusal| refusal.code == "format.meta.unsupported")
            .count(),
        1
    );
    assert_refused_at(
        &collected,
        "format.success.headers.unsupported",
        "/formats/bare/success/item/headers",
    )?;
    assert_eq!(
        refusal_of(&collected, "format.success.slot.unsupported")?.message,
        "The success envelope slot '$clock' is not generated by the test target yet: no reference contract carries it, so it waits for a consumer after 1.0."
    );

    let without_payload = plan_only(&["getTask"], Releases::Generated, |document| {
        put(
            document,
            "/formats/bare/success/item",
            "body",
            slot("status"),
        )
    })?;

    assert_refused_at(
        &without_payload,
        "format.success.envelope.unsupported",
        "/formats/bare/success/item/body",
    )
}

#[test]
fn a_page_header_written_from_an_object_or_an_array_is_refused_by_name() -> TestResult {
    let collected = plan_only(&["listTasks"], Releases::Generated, |document| {
        put(
            document,
            "/pagings/cursor/response",
            "headers",
            json!([
                {"name": "X-Total", "value": slot("total")},
                {"name": "X-Items", "value": slot("items")},
            ]),
        )
    })?;

    assert_eq!(
        collected
            .refusals
            .iter()
            .filter(|refusal| refusal.code == "paging.response.header.unsupported")
            .count(),
        1
    );
    assert_refused_at(
        &collected,
        "paging.response.header.unsupported",
        "/pagings/cursor/response/headers/1/value",
    )
}

#[test]
fn a_bucket_key_read_from_a_place_the_server_does_not_read_is_refused_by_name() -> TestResult {
    let collected = plan_only(&["createTask"], Releases::Generated, |document| {
        put(
            document,
            "/buckets/write",
            "key",
            json!([{"in": "principal", "name": "userId"}, {"in": "header", "name": "X-Key"}, {"in": "path"}]),
        )
    })?;
    let at_bucket_keys: Vec<&str> = collected
        .refusals
        .iter()
        .filter(|refusal| refusal.code == "bucket.key.unsupported")
        .filter_map(|refusal| refusal.member.as_deref())
        .collect();

    assert_eq!(
        at_bucket_keys,
        ["/buckets/write/key/1", "/buckets/write/key/2"]
    );

    Ok(())
}

#[test]
fn a_bucket_the_ir_does_not_declare_is_refused_as_inconsistent() -> TestResult {
    let collected = plan_only(&["createTask"], Releases::Generated, |document| {
        json_at_mut(document, "/buckets")?
            .as_object_mut()
            .ok_or("the buckets are no object")?
            .clear();

        Ok(())
    })?;

    assert_eq!(
        refusal_of(&collected, "bucket.undeclared")?.message,
        "The bucket 'write' is not declared."
    );

    Ok(())
}

#[test]
fn the_headers_a_response_writes_are_kept_by_operation_and_status() -> TestResult {
    let ir = reference_ir_with("tasksResponses", |_| Ok(()))?;
    let request = KeptFormsRequest {
        target: TARGET,
        releases: &[],
    };

    let collected = plan_kept_forms(&ir, &request)?;
    let legacy_note = collected
        .plan
        .response_headers
        .get(&OperationId::from_static("legacyNote"))
        .ok_or("legacyNote writes no response header")?;

    assert_eq!(collected.refusals, []);
    assert_eq!(legacy_note.len(), 1);
    assert_eq!(legacy_note[0].status, 200);
    assert_eq!(
        legacy_note[0]
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["ETag", "Deprecation", "Sunset", "Link"]
    );

    Ok(())
}

#[test]
fn a_top_level_pointer_is_one_non_empty_member_below_the_root() {
    assert!(is_top_level_pointer("/name"));
    assert!(!is_top_level_pointer(""));
    assert!(!is_top_level_pointer("/"));
    assert!(!is_top_level_pointer("/a/b"));
    assert!(!is_top_level_pointer("/name/"));
    assert!(!is_top_level_pointer("name"));
}

// Every `schemaInvalid` binding of the reference contract fills `errors` from the issue member.
fn read_issue_member_in_schema_invalid_params(document: &mut Value, member: &str) -> TestResult {
    let operations = json_at_mut(document, "/operations")?
        .as_array_mut()
        .ok_or("the operations are no array")?;

    for operation in operations {
        let Some(errors) = operation.get_mut("errors").and_then(Value::as_array_mut) else {
            continue;
        };

        for error in errors {
            let Some(roles) = error.get_mut("roles").and_then(Value::as_array_mut) else {
                continue;
            };

            for role in roles
                .iter_mut()
                .filter(|role| role["role"] == "schemaInvalid")
            {
                role["params"] = json!({"kind": "object", "members": [
                    {"name": {"kind": "text", "text": "errors"}, "value": {
                        "kind": "group", "of": "issues",
                        "by": {"kind": "slot", "slot": "item", "path": [member]},
                        "as": {"kind": "slot", "slot": "item", "path": ["rule"]},
                    }},
                ]});
            }
        }
    }

    Ok(())
}

fn plan_for_target(target: TargetId, member: &str) -> TestResult<Collected<KeptForms>> {
    let ir = reference_ir_with("tasks", |document| {
        read_issue_member_in_schema_invalid_params(document, member)
    })?;
    let request = KeptFormsRequest {
        target,
        releases: &[],
    };

    Ok(plan_kept_forms(&ir, &request)?)
}

#[test]
fn a_schema_invalid_binding_reading_an_issue_member_is_refused_where_the_target_does_not_fill_it()
-> TestResult {
    for member in ["field", "message"] {
        let collected = plan_for_target(TARGET, member)?;
        let refusal = refusal_of(&collected, "error.issue.member.unfilled")?;

        assert_eq!(
            refusal.message,
            format!(
                "The role 'schemaInvalid' fills 'errors' from '$item.{member}', which the test target does not fill."
            )
        );
        assert!(
            refusal
                .member
                .as_deref()
                .is_some_and(|at| at.ends_with("/roles/0/params")),
            "{:?}",
            refusal.member
        );
    }

    Ok(())
}

#[test]
fn a_target_that_fills_the_issue_members_accepts_a_binding_reading_them() -> TestResult {
    for member in ["field", "message"] {
        let collected = plan_for_target(TargetId::new("laravel"), member)?;

        assert_eq!(codes_of(&collected), Vec::<&str>::new(), "member {member}");
    }

    Ok(())
}

#[test]
fn a_schema_invalid_binding_reading_other_issue_members_is_accepted_on_every_target() -> TestResult
{
    let collected = plan_for_target(TARGET, "pointer")?;

    assert_eq!(codes_of(&collected), Vec::<&str>::new());

    Ok(())
}

const WHOLE_PRINCIPAL: PrincipalReading = PrincipalReading::Schema {
    typed_formats: &["int64"],
};

fn string_of_format(format: &str) -> Value {
    json!({"kind": "scalar", "type": "string", "format": format, "refinements": {}})
}

// `getTask` with members added to its principal; the member at index 0 is `userId`.
fn plan_principal(
    principals: PrincipalReading,
    members: Vec<(&str, Value)>,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<Collected<KeptForms>> {
    let ir = reference_ir_with("tasks", |document| {
        keep(document, Kept::Only(&["getTask"]))?;

        let properties = json_at_mut(document, "/schemas/UserPrincipal/properties")?
            .as_array_mut()
            .ok_or("the principal has no properties")?;
        let template = properties
            .first()
            .cloned()
            .ok_or("the principal is empty")?;

        for (name, changes) in members {
            let mut property = template.clone();

            property["name"] = json!(name);

            for (key, value) in changes.as_object().ok_or("the changes are no object")? {
                property[key] = value.clone();
            }

            properties.push(property);
        }

        edit(document)
    })?;
    let request = KeptFormsRequest {
        target: TARGET,
        releases: &[],
    };

    let reading = SchemaReading {
        principals,
        typed_string_formats: &[],
    };

    Ok(plan_kept_forms_with_reading(&ir, &request, reading)?)
}

#[test]
fn a_string_format_the_target_types_is_kept_in_a_parameter_and_only_on_a_string() -> TestResult {
    for (format, ty, code) in [
        ("date", "string", None),
        ("decimal", "string", None),
        ("date", "integer", Some("format.string.unsupported")),
        ("int64", "integer", Some("format.wide.unsupported")),
    ] {
        let ir = reference_ir_with("tasks", |document| {
            keep(document, Kept::Only(&["getTask"]))?;
            put(
                document,
                "/operations/0/params/path/0",
                "type",
                json!({"kind": "scalar", "type": ty, "format": format, "refinements": {}}),
            )
        })?;
        let request = KeptFormsRequest {
            target: TARGET,
            releases: &[],
        };
        let reading = SchemaReading {
            principals: WHOLE_PRINCIPAL,
            typed_string_formats: &["date", "decimal"],
        };
        let collected = plan_kept_forms_with_reading(&ir, &request, reading)?;

        assert_eq!(
            codes_of(&collected),
            Vec::from_iter(code),
            "{ty} of format {format}"
        );
    }

    Ok(())
}

#[test]
fn a_principal_read_whole_is_kept_and_refused_as_the_schema_of_a_body() -> TestResult {
    let members = vec![
        ("email", json!({"type": string_of_format("email")})),
        ("theme", json!({"default": "light"})),
        (
            "labels",
            json!({"type": {"kind": "ref", "schema": "Labels"}}),
        ),
    ];
    let collected = plan_principal(WHOLE_PRINCIPAL, members, |document| {
        let mut labels = json_at_mut(document, "/schemas/UserPrincipal")?.clone();

        labels["id"] = json!("Labels");
        labels["kind"] = json!("map");
        labels["values"] = string_of_format("uuid");

        put(document, "/schemas", "Labels", labels)
    })?;

    assert_refused_at(
        &collected,
        "format.string.unsupported",
        "/schemas/UserPrincipal/properties/1/type/format",
    )?;
    assert_refused_at(
        &collected,
        "property.default.unsupported",
        "/schemas/UserPrincipal/properties/2/default",
    )?;
    assert_refused_at(&collected, "schema.map.unsupported", "/schemas/Labels")?;
    assert_eq!(collected.refusals.len(), 3, "{:?}", codes_of(&collected));

    let principals = collected
        .plan
        .objects
        .iter()
        .filter(|id| id.as_str() == "UserPrincipal")
        .count();

    assert_eq!(principals, 1);

    Ok(())
}

#[test]
fn a_format_a_principal_keeps_is_still_refused_in_a_body_of_the_same_schema() -> TestResult {
    let account = || {
        vec![(
            "account",
            json!({"type": {"kind": "scalar", "type": "integer", "format": "int64", "refinements": {}}}),
        )]
    };
    let principal_only = plan_principal(WHOLE_PRINCIPAL, account(), unedited)?;
    let answered_too = plan_principal(WHOLE_PRINCIPAL, account(), |document| {
        put(
            document,
            "/operations/0/responses/0",
            "body",
            json!({"kind": "ref", "schema": "UserPrincipal"}),
        )
    })?;

    assert_eq!(codes_of(&principal_only), Vec::<&str>::new());
    assert_refused_at(
        &answered_too,
        "format.wide.unsupported",
        "/schemas/UserPrincipal/properties/1/type/format",
    )?;

    Ok(())
}

#[test]
fn a_principal_read_for_its_enums_leaves_its_members_to_the_target() -> TestResult {
    let members = || {
        vec![
            ("email", json!({"type": string_of_format("email")})),
            ("theme", json!({"default": "light"})),
        ]
    };
    let enums = plan_principal(PrincipalReading::Enums, members(), unedited)?;
    let with_defaults = plan_principal(PrincipalReading::EnumsAndDefaults, members(), unedited)?;

    assert_eq!(codes_of(&enums), Vec::<&str>::new());
    assert_eq!(
        codes_of(&with_defaults),
        vec!["property.default.unsupported"]
    );

    Ok(())
}
