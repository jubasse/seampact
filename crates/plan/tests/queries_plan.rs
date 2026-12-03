//! The query plan of an api over its client: forms, names, filled headers, freshness, the
//! next-page rule and the refusals.

use seampact_ir::{ContractIr, OperationId};
use seampact_plan::queries::{
    NextPageEvidence, NextPageRule, PagedPosition, PlannedQueries, QueryForm, QueryOperation,
    RequestPlacement, plan_queries,
};
use seampact_plan::refusal_code;
use seampact_plan::target_options::InfiniteMode;
use seampact_target::{ClientDescriptor, Refusal, TargetFailure};
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir, reference_ir_with, refusals_of,
};
use serde_json::{Map, Value, json};

const LARAVEL_TASKS_IR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/golden/pack-laravel/tasks.ir.json"
);

fn laravel_ir_with(edit: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    let mut document: Value = serde_json::from_str(&std::fs::read_to_string(LARAVEL_TASKS_IR)?)?;

    edit(&mut document)?;

    Ok(ContractIr::from_json_text(&document.to_string())?)
}

// The client descriptor the fetch client writes: one method per operation, named after the
// operation id unless `methods` says otherwise.
fn client_of(ir: &ContractIr, methods: &[(&str, &str)]) -> TestResult<ClientDescriptor> {
    let operations: Map<String, Value> = ir
        .operations
        .iter()
        .map(|operation| {
            let id = operation.id.as_str();
            let method = methods
                .iter()
                .find(|(operation_id, _)| *operation_id == id)
                .map_or(id, |(_, method)| *method);

            (id.to_owned(), json!({ "method": method }))
        })
        .collect();

    Ok(serde_json::from_value(json!({
        "style": "fetch",
        "errorStyle": "result",
        "exports": {
            "createClient": { "module": "index", "export": "createClient" },
            "Client": { "module": "index", "export": "Client" },
            "ContractError": { "module": "index", "export": "ContractError" },
            "CallOptions": { "module": "index", "export": "CallOptions" }
        },
        "operations": operations
    }))?)
}

fn planned(ir: &ContractIr, infinite: InfiniteMode) -> TestResult<PlannedQueries> {
    Ok(plan_queries(ir, &client_of(ir, &[])?, infinite).map_err(|failure| failure.to_string())?)
}

fn operation_of<'plan>(
    queries: &'plan PlannedQueries,
    operation_id: &str,
) -> TestResult<&'plan QueryOperation> {
    queries
        .plan
        .operations
        .iter()
        .find(|operation| operation.operation_id.as_str() == operation_id)
        .ok_or_else(|| format!("no planned operation '{operation_id}'").into())
}

fn refusals_of_plan(ir: &ContractIr, client: &ClientDescriptor) -> TestResult<Vec<Refusal>> {
    match plan_queries(ir, client, InfiniteMode::On) {
        Err(failure) => refusals_of(failure),
        Ok(_) => Err("expected a refusal".into()),
    }
}

fn first_paging_style(document: &mut Value) -> TestResult<&mut Value> {
    json_at_mut(document, "/pagings")?
        .as_object_mut()
        .and_then(|styles| styles.values_mut().next())
        .ok_or_else(|| "the IR declares no paging style".into())
}

#[test]
fn a_safe_paged_operation_is_a_query_with_an_infinite_query_on_its_cursor() -> TestResult {
    let queries = planned(&reference_ir("tasks")?, InfiniteMode::On)?;
    let list_tasks = operation_of(&queries, "listTasks")?;

    assert_eq!(list_tasks.form, QueryForm::Query);
    assert_eq!(list_tasks.resource.as_deref(), Some("tasks"));
    assert_eq!(list_tasks.names.base, "listTasks");
    assert_eq!(list_tasks.names.options, "listTasksOptions");
    assert_eq!(list_tasks.names.hook, "useListTasks");

    let infinite = list_tasks.names.infinite.as_ref().ok_or("no infinite")?;

    assert_eq!(infinite.options, "listTasksInfiniteOptions");
    assert_eq!(infinite.hook, "useListTasksInfinite");
    assert_eq!(infinite.key, "listTasksInfinite");

    let Some(NextPageRule::Cursor { member }) = &list_tasks.next_page else {
        return Err("expected a cursor rule".into());
    };

    assert_eq!(member.placement, RequestPlacement::Query);
    assert_eq!(member.key, "cursor");
    assert_eq!(list_tasks.filled_header_keys, Vec::<String>::new());

    Ok(())
}

#[test]
fn an_unsafe_operation_is_a_mutation_with_its_idempotency_header_filled_by_the_client() -> TestResult
{
    let queries = planned(&reference_ir("tasks")?, InfiniteMode::On)?;
    let create_task = operation_of(&queries, "createTask")?;

    assert_eq!(create_task.form, QueryForm::Mutation);
    assert_eq!(create_task.names.options, "createTaskMutationOptions");
    assert_eq!(create_task.names.hook, "useCreateTask");
    assert_eq!(create_task.resource.as_deref(), Some("tasks"));
    assert_eq!(create_task.filled_header_keys, ["idempotency-key"]);
    assert_eq!(
        create_task.idempotency_header_key.as_deref(),
        Some("idempotency-key")
    );
    assert!(!create_task.needs_timeout);
    assert_eq!(create_task.next_page, None);

    Ok(())
}

#[test]
fn a_safe_operation_with_a_body_is_a_query_and_one_without_a_resource_has_none() -> TestResult {
    let queries = planned(&reference_ir("tasks")?, InfiniteMode::On)?;

    assert_eq!(
        operation_of(&queries, "getTasksBatch")?.form,
        QueryForm::Query
    );
    assert_eq!(operation_of(&queries, "health")?.resource, None);

    Ok(())
}

#[test]
fn freshness_is_the_contracts_max_age_and_zero_without_cache_directives() -> TestResult {
    let queries = planned(&reference_ir("tasks")?, InfiniteMode::On)?;

    assert_eq!(
        operation_of(&queries, "getPreferences")?.freshness_ms,
        60_000
    );
    assert_eq!(operation_of(&queries, "getTask")?.freshness_ms, 0);

    Ok(())
}

#[test]
fn a_response_that_is_never_stored_has_no_freshness_whatever_its_directives_hold() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let index = operation_index(document, "getPreferences")?;

        *json_at_mut(document, &format!("/operations/{index}/cache/noStore"))? = json!(true);

        Ok(())
    })?;
    let queries = planned(&ir, InfiniteMode::On)?;

    assert_eq!(operation_of(&queries, "getPreferences")?.freshness_ms, 0);

    Ok(())
}

#[test]
fn a_deadline_header_without_a_budget_needs_a_timeout_and_is_filled_by_the_client() -> TestResult {
    let queries = planned(&reference_ir("tasksService")?, InfiniteMode::On)?;
    let get_task = operation_of(&queries, "getTask")?;

    assert!(get_task.needs_timeout);
    assert_eq!(get_task.filled_header_keys, ["x-deadline"]);

    Ok(())
}

#[test]
fn a_page_style_moves_its_page_number_while_its_facts_say_a_page_follows() -> TestResult {
    let ir = laravel_ir_with(|_| Ok(()))?;
    let queries = planned(&ir, InfiniteMode::On)?;
    let list_tasks = operation_of(&queries, "listTasks")?;

    let Some(NextPageRule::Paged {
        position,
        member,
        limit,
        base,
        evidence,
        ..
    }) = &list_tasks.next_page
    else {
        return Err("expected a paged rule".into());
    };

    assert_eq!(*position, PagedPosition::Page);
    assert_eq!(member.key, "page");
    assert_eq!(member.placement, RequestPlacement::Query);
    assert_eq!(
        limit.as_ref().map(|limit| limit.key.as_str()),
        Some("per_page")
    );
    assert_eq!(*base, 1);
    assert!(evidence.contains(&NextPageEvidence::TotalPages));

    Ok(())
}

#[test]
fn a_paged_operation_whose_style_gives_no_next_position_keeps_its_plain_query_with_a_warning()
-> TestResult {
    let ir = laravel_ir_with(|document| {
        first_paging_style(document)?["response"] = json!({
            "body": { "kind": "slot", "slot": "items", "path": [] },
            "meta": [],
            "headers": [],
            "links": []
        });

        Ok(())
    })?;
    let queries = planned(&ir, InfiniteMode::On)?;

    assert_eq!(operation_of(&queries, "listTasks")?.names.infinite, None);

    let warning = queries
        .warnings
        .iter()
        .find(|warning| {
            warning.code == refusal_code::PAGING_INFINITE_SKIPPED
                && warning.operation.as_ref().map(OperationId::as_str) == Some("listTasks")
        })
        .ok_or("no paging.infinite.skipped warning")?;

    assert_eq!(
        warning.operation.as_ref().map(OperationId::as_str),
        Some("listTasks")
    );
    assert!(
        warning.message.contains(
            "gives no next-page fact ('more', 'totalPages', 'total' with a limit, or a 'next' link)"
        ),
        "{}",
        warning.message
    );
    assert!(
        warning
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/paging")),
        "{:?}",
        warning.member
    );

    Ok(())
}

#[test]
fn a_since_style_gets_no_infinite_query_with_a_warning_naming_why() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        first_paging_style(document)?["position"] = json!("since");

        Ok(())
    })?;
    let queries = planned(&ir, InfiniteMode::On)?;

    assert!(
        queries
            .warnings
            .iter()
            .any(|warning| warning.message.contains("'since'")),
        "{:?}",
        queries.warnings
    );

    Ok(())
}

#[test]
fn infinite_off_plans_no_infinite_query_and_warns_about_none() -> TestResult {
    let queries = planned(&reference_ir("tasks")?, InfiniteMode::Off)?;

    assert!(matches!(queries.warnings.as_slice(), []));
    assert!(
        queries
            .plan
            .operations
            .iter()
            .all(|operation| operation.names.infinite.is_none())
    );

    Ok(())
}

#[test]
fn two_operations_whose_generated_names_meet_are_refused_by_name_with_both_operation_ids()
-> TestResult {
    let ir = reference_ir("tasks")?;
    let client = client_of(&ir, &[("getTask", "listTasksInfinite")])?;
    let refusals = refusals_of_plan(&ir, &client)?;
    let collision = refusals
        .iter()
        .find(|refusal| {
            refusal.code == refusal_code::NAMES_COLLISION
                && refusal.operation.as_ref().map(OperationId::as_str) == Some("listTasks")
        })
        .ok_or("no collision refused at listTasks")?;

    assert!(
        collision.message.contains("the operation 'getTask'"),
        "{}",
        collision.message
    );
    assert!(collision.message.contains("of the factory's result"));

    Ok(())
}

#[test]
fn a_method_named_like_a_member_every_keys_object_has_is_refused() -> TestResult {
    let ir = reference_ir("tasks")?;
    let client = client_of(&ir, &[("getTask", "all")])?;
    let refusals = refusals_of_plan(&ir, &client)?;

    assert!(
        refusals.iter().any(|refusal| refusal
            .message
            .contains("is already the name of a member every factory has")),
        "{refusals:?}"
    );

    Ok(())
}

#[test]
fn an_operation_the_client_leaves_out_is_refused() -> TestResult {
    let ir = reference_ir("tasks")?;
    let mut client = client_of(&ir, &[])?;

    client.operations.shift_remove("getTask");

    let refusals = refusals_of_plan(&ir, &client)?;

    assert_eq!(refusals.len(), 1);
    assert_eq!(
        refusals[0].code,
        refusal_code::LINK_CLIENT_OPERATION_MISSING
    );
    assert_eq!(
        refusals[0].operation.as_ref().map(OperationId::as_str),
        Some("getTask")
    );

    Ok(())
}

#[test]
fn the_resource_types_are_sorted_in_utf16_order_each_once() -> TestResult {
    // U+1F600 is the surrogate pair D83D DE00: before U+FFFF in UTF-16 order, after it in bytes.
    let ir = reference_ir_with("tasks", |document| {
        for (operation_id, resource) in [("getTask", "\u{FFFF}"), ("getDraft", "\u{1F600}")] {
            let index = operation_index(document, operation_id)?;

            *json_at_mut(document, &format!("/operations/{index}/resource/type"))? =
                json!(resource);
        }

        Ok(())
    })?;
    let queries = planned(&ir, InfiniteMode::On)?;
    let resources = &queries.plan.resources;
    let emoji = resources
        .iter()
        .position(|resource| resource == "\u{1F600}");
    let bmp_last = resources.iter().position(|resource| resource == "\u{FFFF}");

    assert!(emoji < bmp_last, "{resources:?}");
    assert!(emoji.is_some());

    let mut once = resources.clone();

    once.dedup();

    assert_eq!(&once, resources);

    Ok(())
}

#[test]
fn the_api_name_is_the_schema_identifier_of_the_api() -> TestResult {
    let queries = planned(&reference_ir("tasks")?, InfiniteMode::On)?;

    assert_eq!(queries.plan.api_name, "Tasks");

    Ok(())
}

#[test]
fn a_plan_with_no_refusal_never_answers_a_failure() -> TestResult {
    let ir = reference_ir("tasks")?;

    assert!(!matches!(
        plan_queries(&ir, &client_of(&ir, &[])?, InfiniteMode::On),
        Err(TargetFailure::Refused(_) | TargetFailure::Internal(_))
    ));

    Ok(())
}
