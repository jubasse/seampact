//! What every Node server target refuses by name: a recorded contract with one edit each,
//! generated through the registry with its types and validators links.

mod support;

use seampact_ir::ContractIr;
use seampact_target::{LinkKind, LinkSet};
use seampact_target_testing::{
    TestResult, golden_ir, json_at_mut, json_items_at_mut, operation_index, reference_ir,
    reference_ir_with, validators_link,
};
use serde_json::{Value, json};
use support::{Answer, answer, answers_of, refusals_of_generating, types_links};

const NODE_SERVERS: [&str; 6] = ["nestjs", "fastify", "express", "adonis", "hono", "nextjs"];

const ARTEFACTS: [&str; 2] = ["boundary", "index"];

/// Leaves `operation_id` as the only operation of the IR `document`, the smallest contract that
/// shows a form.
fn keep_only(document: &mut Value, operation_id: &str) -> TestResult {
    let index = operation_index(document, operation_id)?;
    let operations = json_items_at_mut(document, "/operations")?;
    let kept = operations.swap_remove(index);

    operations.clear();
    operations.push(kept);

    Ok(())
}

/// The links a server entry gives: the types of every operation and schema of `ir`, and its
/// standard-schema validators.
fn server_links(ir: &ContractIr) -> TestResult<LinkSet> {
    let mut links = types_links(ir)?;

    links.insert(
        LinkKind::Validators,
        validators_link(ir, "standard-schema")?,
    );

    Ok(links)
}

/// Asserts that every Node server answers `ir` with exactly the `expected` refusals.
fn assert_every_node_server_answers(
    ir: &ContractIr,
    artefacts: &[&str],
    expected: &[Answer],
) -> TestResult {
    let links = server_links(ir)?;

    for target in NODE_SERVERS {
        let refusals = refusals_of_generating(target, ir, &links, artefacts)?;

        assert_eq!(answers_of(&refusals), expected, "target {target}");
    }

    Ok(())
}

#[test]
fn every_node_server_generates_the_reference_contract() -> TestResult {
    assert_every_node_server_answers(&reference_ir("tasks")?, &ARTEFACTS, &[])?;
    assert_every_node_server_answers(
        &one_operation("tasks", "getTask", |_| Ok(()))?,
        &ARTEFACTS,
        &[],
    )?;
    assert_every_node_server_answers(
        &one_operation("tasks", "createTask", |_| Ok(()))?,
        &ARTEFACTS,
        &[],
    )
}

/// The reference contract `api` with `operation_id` alone, after `edit`.
fn one_operation(
    api: &str,
    operation_id: &str,
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<ContractIr> {
    reference_ir_with(api, |document| {
        keep_only(document, operation_id)?;
        edit(document)
    })
}

/// The bearer scheme of the reference `getTask` replaced by a scheme written as `members`.
fn get_task_with_bearer_scheme(members: Value) -> TestResult<ContractIr> {
    one_operation("tasks", "getTask", |document| {
        let origin = json_at_mut(document, "/schemes/bearer/origin")?.take();
        let mut replacement = members;
        let written = replacement.as_object_mut().ok_or("no scheme members")?;

        written.insert("id".to_owned(), json!("bearer"));
        written.insert("origin".to_owned(), origin);
        *json_at_mut(document, "/schemes/bearer")? = replacement;

        Ok(())
    })
}

#[test]
fn a_principal_with_variants_is_refused_on_every_node_server() -> TestResult {
    let ir = one_operation("tasks", "getTask", |document| {
        json_at_mut(document, "/identities/user")?["principal"] = json!({
            "kind": "variants",
            "variants": { "viewer": "UserPrincipal", "device": "ServicePrincipal" },
        });

        Ok(())
    })?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[answer(
            "principal.variants.unsupported",
            "getTask",
            "/operations/0/access",
        )],
    )
}

#[test]
fn a_response_identity_header_is_refused_on_every_node_server() -> TestResult {
    let ir = one_operation("tasksService", "getTask", |document| {
        document["headers"]["rightsVersion"] = json!({
            "id": "rightsVersion",
            "semantic": "versionToken",
            "request": "If-Rights-Version",
            "response": "X-Rights-Version",
            "origin": { "layer": "api", "pointer": "/headers/rightsVersion" },
        });
        json_at_mut(document, "/identities/service")?["headers"] = json!([{
            "header": "rightsVersion",
            "for": "writes",
            "required": false,
            "origin": { "layer": "api", "pointer": "/identities/service/headers/rightsVersion" },
        }]);

        Ok(())
    })?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[answer(
            "identity.response.header.unsupported",
            "getTask",
            "/headers/rightsVersion",
        )],
    )
}

#[test]
fn a_scope_resolved_by_the_application_is_refused_on_every_node_server() -> TestResult {
    let ir = one_operation("tasks", "getTask", |document| {
        json_at_mut(document, "/operations/0/scopes/0")?["source"] = json!({ "in": "resolver" });

        Ok(())
    })?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[answer(
            "scope.source.unsupported",
            "getTask",
            "/operations/0/scopes/0/source",
        )],
    )
}

#[test]
fn a_page_body_the_boundary_does_not_render_is_refused_on_every_node_server() -> TestResult {
    let ir = golden_ir("pack-hal", "tasks")?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[
            answer(
                "format.success.envelope.unsupported",
                "",
                "/formats/hal/success/item/body",
            ),
            answer(
                "paging.response.items.unsupported",
                "",
                "/pagings/halPages/response/body",
            ),
            answer(
                "paging.sort.style.unsupported",
                "",
                "/pagings/halPages/request/2/style",
            ),
            answer(
                "paging.response.slot.unsupported",
                "",
                "/pagings/halPages/response/body",
            ),
            answer(
                "format.memberName.unsupported",
                "",
                "/pagings/halPages/response/body/members/0/members/0",
            ),
        ],
    )
}

#[test]
fn the_api_platform_packs_page_slots_are_refused_on_every_node_server() -> TestResult {
    let ir = golden_ir("pack-api-platform", "tasks")?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[
            answer(
                "format.template.unsupported",
                "",
                "/formats/jsonld/error/body/members/1",
            ),
            answer(
                "format.template.unsupported",
                "",
                "/formats/jsonld/error/body/members/3",
            ),
            answer(
                "format.success.envelope.unsupported",
                "",
                "/formats/jsonld/success/item/body",
            ),
            answer(
                "paging.response.items.unsupported",
                "",
                "/pagings/hydra/response/body",
            ),
            answer(
                "paging.sort.style.unsupported",
                "",
                "/pagings/hydra/request/2/style",
            ),
            answer(
                "paging.response.slot.unsupported",
                "",
                "/pagings/hydra/response/body",
            ),
            answer(
                "format.template.unsupported",
                "",
                "/pagings/hydra/response/body/members/0",
            ),
        ],
    )
}

#[test]
fn a_query_api_key_scheme_is_refused_on_every_node_server() -> TestResult {
    let ir = get_task_with_bearer_scheme(json!({ "kind": "query", "name": "api_key" }))?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[answer(
            "scheme.query.unsupported",
            "getTask",
            "/operations/0/access",
        )],
    )
}

#[test]
fn an_http_basic_scheme_is_refused_on_every_node_server() -> TestResult {
    let ir = get_task_with_bearer_scheme(json!({ "kind": "basic" }))?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[answer(
            "scheme.basic.unsupported",
            "getTask",
            "/operations/0/access",
        )],
    )
}

#[test]
fn native_access_hooks_are_refused_by_name_on_every_node_server() -> TestResult {
    let ir = one_operation("tasks", "getTask", |_| Ok(()))?;
    let links = server_links(&ir)?;

    for target in NODE_SERVERS {
        let refusals =
            refusals_of_generating(target, &ir, &links, &["boundary", "index", "accessHooks"])?;

        assert_eq!(
            answers_of(&refusals),
            [answer("artefact.unknown", "", "")],
            "target {target}"
        );
        assert!(
            refusals[0].message.contains("'accessHooks'"),
            "target {target}: {}",
            refusals[0].message
        );
    }

    Ok(())
}

#[test]
fn a_field_right_below_the_top_level_is_refused_on_every_node_server() -> TestResult {
    let ir = one_operation("tasks", "createTask", |document| {
        json_items_at_mut(document, "/operations/0/fieldRights")?.push(json!({
            "schema": "CreateTask",
            "pointer": "/details/budget",
            "right": "tasks.read",
            "direction": "input",
            "inputPolicy": "reject",
            "derivedFrom": {
                "derivation": "fieldRight.restricted",
                "from": [{ "layer": "api", "pointer": "/access" }],
            },
        }));

        Ok(())
    })?;

    assert_every_node_server_answers(
        &ir,
        &ARTEFACTS,
        &[answer(
            "fieldRight.nestedPointer.unsupported",
            "createTask",
            "/operations/0/fieldRights/2/pointer",
        )],
    )
}
