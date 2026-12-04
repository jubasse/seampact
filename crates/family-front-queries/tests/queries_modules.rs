//! The shared halves of a front framework over the reference api: the refusal of a client that
//! throws, the plan gate, the operation types, the keys, the `TanStack Query` and plain fetch
//! modules, the hooks module and the files of a framework.

use seampact_family_front_queries::{
    ErrorMember, FRONT_RUNTIME_TYPE_NAMES, FetchQueriesOptions, FrontFramework, FrontModuleSources,
    ITEMS_OF, QueriesImports, TanstackAdapter, TanstackHooks, TanstackQueriesOptions, UnitsImports,
    constant_case_of, fetch_queries_module_source, front_module_files, keys_object_source,
    next_page_constants, operation_types_source, plan_front_queries, refusal_code,
    refuse_unsupported_client_error_style, runtime_indexed_module, tanstack_hooks_module_source,
    tanstack_queries_module_source,
};
use seampact_ir::ContractIr;
use seampact_plan::queries::{QueryOperation, QueryPlan, plan_queries};
use seampact_plan::target_options::{FrontErrors, InfiniteMode, InvalidateMode, StaleTimeMode};
use seampact_target::{ClientDescriptor, ClientErrorStyle, ImportSpecifierStyle};
use seampact_target_testing::{TestResult, reference_ir};
use serde_json::{Map, Value, json};

static REACT_LIKE: FrontFramework = FrontFramework {
    id: "react",
    queries_module: "queries",
    units_module: "hooks",
    unit_noun: "hook",
    units_suffix: "Hooks",
    client_directive: Some("\"use client\";"),
    libraries: &["tanstack", "fetch"],
    no_cache_library: "fetch",
};

const ADAPTER: TanstackAdapter = TanstackAdapter {
    module: "@tanstack/react-query",
    query_options_type: "UseQueryOptions",
    infinite_query_options_type: "UseInfiniteQueryOptions",
    mutation_options_type: "UseMutationOptions",
    entry_points: "useQuery, useInfiniteQuery and useMutation",
    query_options_trailing_arguments: ", QueryKey",
    infinite_caller_omissions: &[],
    query_key_source: None,
};

const TANSTACK_OPTIONS: TanstackQueriesOptions = TanstackQueriesOptions {
    errors: FrontErrors::Throw,
    invalidate: InvalidateMode::Resource,
    stale_time: StaleTimeMode::Contract,
};

fn client_of(ir: &ContractIr, error_style: &str) -> TestResult<ClientDescriptor> {
    let operations: Map<String, Value> = ir
        .operations
        .iter()
        .map(|operation| {
            let id = operation.id.as_str();

            (id.to_owned(), json!({ "method": id }))
        })
        .collect();

    Ok(serde_json::from_value(json!({
        "style": "fetch",
        "errorStyle": error_style,
        "exports": {
            "createClient": { "module": "index", "export": "createClient" },
            "Client": { "module": "index", "export": "Client" },
            "ContractError": { "module": "index", "export": "ContractError" },
            "CallOptions": { "module": "index", "export": "CallOptions" }
        },
        "operations": operations
    }))?)
}

fn plan_of(api: &str) -> TestResult<QueryPlan> {
    let ir = reference_ir(api)?;
    let client = client_of(&ir, "result")?;

    Ok(plan_queries(&ir, &client, InfiniteMode::On)
        .map_err(|failure| failure.to_string())?
        .plan)
}

fn operation_of<'plan>(plan: &'plan QueryPlan, id: &str) -> TestResult<&'plan QueryOperation> {
    plan.operations
        .iter()
        .find(|operation| operation.operation_id.as_str() == id)
        .ok_or_else(|| format!("no operation {id}").into())
}

fn imports() -> QueriesImports {
    QueriesImports {
        client: "./index.js".to_owned(),
        runtime: "./query-runtime.js".to_owned(),
    }
}

#[test]
fn a_client_that_returns_its_errors_is_never_refused() {
    for errors in [FrontErrors::Throw, FrontErrors::Data] {
        assert_eq!(
            refuse_unsupported_client_error_style(errors, ClientErrorStyle::Result),
            Vec::new()
        );
    }
}

#[test]
fn a_client_that_throws_is_refused_by_name_with_or_without_errors_data() {
    let data = refuse_unsupported_client_error_style(FrontErrors::Data, ClientErrorStyle::Throw);
    let thrown = refuse_unsupported_client_error_style(FrontErrors::Throw, ClientErrorStyle::Throw);

    assert_eq!(data.len(), 1);
    assert_eq!(data[0].code, refusal_code::OPTIONS_ERRORS_UNSUPPORTED);
    assert_eq!(data[0].member.as_deref(), Some("/errors"));
    assert_eq!(thrown.len(), 1);
    assert_eq!(
        thrown[0].code,
        refusal_code::LINK_CLIENT_ERROR_STYLE_UNSUPPORTED
    );
    assert_eq!(thrown[0].member.as_deref(), Some(""));
}

#[test]
fn the_gate_refuses_the_style_then_the_targets_own_before_it_plans() -> TestResult {
    let ir = reference_ir("tasks")?;
    let client = client_of(&ir, "throw")?;
    let own = seampact_target::Refusal::new("artefacts.itemsOf.unsupported", "x", "y");
    let outcome = plan_front_queries(
        &ir,
        &client,
        FrontErrors::Throw,
        InfiniteMode::On,
        vec![own],
    );
    let Err(seampact_target::TargetFailure::Refused(refused)) = outcome else {
        return Err("expected refusals".into());
    };

    assert_eq!(
        refused
            .0
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect::<Vec<_>>(),
        [
            refusal_code::LINK_CLIENT_ERROR_STYLE_UNSUPPORTED,
            "artefacts.itemsOf.unsupported"
        ]
    );

    let result_client = client_of(&ir, "result")?;

    assert!(
        plan_front_queries(
            &ir,
            &result_client,
            FrontErrors::Throw,
            InfiniteMode::On,
            Vec::new()
        )
        .is_ok()
    );

    Ok(())
}

#[test]
fn the_operation_types_name_the_operation_id_only_for_a_thrown_error_per_operation() -> TestResult {
    let plan = plan_of("tasks")?;
    let operations = &plan.operations[..1];
    let thrown = operation_types_source(
        "Tasks",
        operations,
        FrontErrors::Throw,
        ErrorMember::PerOperation,
    );
    let data = operation_types_source(
        "Tasks",
        operations,
        FrontErrors::Data,
        ErrorMember::PerOperation,
    );
    let store_wide = operation_types_source(
        "Tasks",
        operations,
        FrontErrors::Throw,
        ErrorMember::StoreWide,
    );
    let first = operations[0].operation_id.as_str();

    assert!(thrown.contains("export interface OperationTypes<Id extends string, Method extends"));
    assert!(thrown.contains(&format!("OperationTypes<\"{first}\", Client[")));
    assert!(thrown.contains("error: ContractError<Id, FailureOf<MethodResult<Method>>> | Error;"));
    assert!(data.contains("export interface OperationTypes<Method extends"));
    assert!(data.contains("error: Error;"));
    assert!(data.contains("data: WithPlainHeaders<MethodResult<Method>>;"));
    assert!(!store_wide.contains("error: "));
    assert!(store_wide.starts_with("type MethodResult<Method>"));

    Ok(())
}

#[test]
fn the_keys_leave_the_filled_headers_out_and_an_infinite_key_follows_its_query() -> TestResult {
    let plan = plan_of("tasks")?;
    let keys = keys_object_source(&plan, None);
    let with_fallback = keys_object_source(&plan, Some("ABSENT"));

    assert!(keys.starts_with(
        "const keys = {\nall: [ROOT] as const,\nresource: (type: TasksResource) => [ROOT, { resource: type }] as const,\n"
    ));
    assert!(keys.contains(
        "listTasks: (request: TasksOperations[\"listTasks\"][\"request\"]) => [ROOT, { resource: \"tasks\" }, \"listTasks\", keyRequest(request, [])] as const,"
    ));
    assert!(keys.contains("listTasksInfinite: (request:"));
    assert!(keys.contains("\"infinite\", keyRequest(request, [])] as const,"));
    assert!(keys.contains("health: (request:"));
    assert!(keys.contains("[ROOT, \"health\", keyRequest"));
    assert!(!keys.contains("createTask:"));
    assert!(with_fallback.contains("keyRequest(request, []) ?? ABSENT"));

    Ok(())
}

#[test]
fn the_next_page_constants_hold_the_rule_as_the_runtime_reads_it() -> TestResult {
    let plan = plan_of("tasks")?;
    let constants = next_page_constants(&plan.operations);
    let list_tasks = operation_of(&plan, "listTasks")?;

    assert_eq!(constant_case_of(list_tasks), "LIST_TASKS");
    assert!(constants.contains(
        &"/** How the infinite query of `listTasks` builds its next page's request. */\nconst LIST_TASKS_PAGES: NextPageRule = {\"position\":\"cursor\",\"member\":{\"in\":\"query\",\"key\":\"cursor\"}};".to_owned()
    ));

    Ok(())
}

#[test]
fn the_tanstack_module_imports_only_what_the_forms_use_and_invalidates_by_resource() -> TestResult {
    let plan = plan_of("tasks")?;
    let source =
        tanstack_queries_module_source(&plan, TANSTACK_OPTIONS, "tasks", &imports(), &ADAPTER);

    assert!(source.starts_with(
        "import { type InfiniteData, infiniteQueryOptions, type UseInfiniteQueryOptions, mutationOptions, type UseMutationOptions, type QueryKey, queryOptions, type UseQueryOptions } from \"@tanstack/react-query\";\nimport { type Client, ContractError } from \"./index.js\";\nimport { type FailureOf, type SuccessOf, successOrThrow, IdempotencyKeys, idempotencyKeyGenerator, withIdempotencyKey, keyRequest, runWithSignal, type NextPageRule, nextPageRequest, type ClientResult, type WithPlainHeaders } from \"./query-runtime.js\";"
    ));
    assert!(source.contains("const ROOT = \"tasks\";"));
    assert!(source.contains(
        "export function createTasksQueries(client: Client, settings: TasksQueriesSettings = {}) {\nconst idempotencyKeys = new IdempotencyKeys("
    ));
    assert!(source.contains("staleTime: 60000,\n...callerOptions,"));
    assert!(source.contains(
        "await context.client.invalidateQueries({ queryKey: keys.resource(\"tasks\") });"
    ));
    assert!(source.contains("export type TasksQueries = ReturnType<typeof createTasksQueries>;"));
    assert!(source.ends_with("};\n}\n\n/** What `createTasksQueries` returns. */\nexport type TasksQueries = ReturnType<typeof createTasksQueries>;"));

    Ok(())
}

#[test]
fn with_invalidate_off_and_stale_time_off_no_mutation_invalidates_and_no_query_sets_a_stale_time()
-> TestResult {
    let plan = plan_of("tasks")?;
    let options = TanstackQueriesOptions {
        errors: FrontErrors::Data,
        invalidate: InvalidateMode::Off,
        stale_time: StaleTimeMode::Off,
    };
    let source = tanstack_queries_module_source(&plan, options, "tasks", &imports(), &ADAPTER);

    assert!(!source.contains("invalidateQueries"));
    assert!(!source.contains("staleTime:"));
    assert!(!source.contains("ContractError"));
    assert!(source.contains("withPlainHeaders(await"));
    assert!(source.contains("import { type Client } from \"./index.js\";"));

    Ok(())
}

#[test]
fn the_fetch_module_has_no_keys_and_a_fetcher_per_operation() -> TestResult {
    let options = FetchQueriesOptions {
        errors: FrontErrors::Throw,
    };
    let source = fetch_queries_module_source(&plan_of("tasks")?, options, &imports());

    assert!(!source.contains("keys:"));
    assert!(source.contains("fetcher: async (signal: AbortSignal): Promise<"));
    assert!(source.contains("call?: TasksOperations[\"listTasks\"][\"call\"]"));
    assert!(source.contains("_attempt: object): Promise<"));
    assert!(source.contains(
        "withIdempotencyKey(request, \"idempotency-key\", () => idempotencyKeys.keyFor(attempt))"
    ));

    Ok(())
}

#[test]
fn a_client_method_that_requires_a_timeout_makes_the_call_parameter_required() -> TestResult {
    let options = FetchQueriesOptions {
        errors: FrontErrors::Data,
    };
    let source = fetch_queries_module_source(&plan_of("tasksService")?, options, &imports());

    assert!(source.contains("call: TasksServiceOperations[\"getTask\"][\"call\"]"));
    assert!(!source.contains("call?:"));

    Ok(())
}

fn stub_unit_sources(operation: &QueryOperation, _api: &str) -> Vec<String> {
    vec![format!("{}: () => 1,", operation.names.hook)]
}

fn stub_extra_imports(forms: seampact_family_front_queries::PlanForms) -> Vec<String> {
    if forms.query {
        vec!["import { extra } from \"extra\";".to_owned()]
    } else {
        Vec::new()
    }
}

#[test]
fn the_hooks_module_wraps_what_a_framework_gives_in_the_shared_factory() -> TestResult {
    let plan = plan_of("tasks")?;
    let hooks = TanstackHooks {
        module: "@tanstack/react-query",
        extra_imports: stub_extra_imports,
        unit_sources: stub_unit_sources,
    };
    let units_imports = UnitsImports {
        client: "./index.js".to_owned(),
        queries: "./queries.js".to_owned(),
        runtime: "./query-runtime.js".to_owned(),
    };
    let source = tanstack_hooks_module_source(
        &plan,
        &REACT_LIKE,
        &hooks,
        Some("\"use client\";"),
        &units_imports,
    );

    assert!(source.starts_with("\"use client\";\n\nimport { type InfiniteData, useInfiniteQuery, useMutation, useQuery } from \"@tanstack/react-query\";\nimport { extra } from \"extra\";\nimport type { Client } from \"./index.js\";\nimport { createTasksQueries, type InfiniteQueryCallerOptions, type MutationCallerOptions, type QueryCallerOptions, type TasksOperations, type TasksQueriesSettings } from \"./queries.js\";"));
    assert!(source.contains("/** The members of `createTasksQueries` and a hook per operation; bind the result to a PascalCase name (`Tasks`). */\nexport function createTasksHooks(client: Client, settings: TasksQueriesSettings = {}) {\nconst queries = createTasksQueries(client, settings);\n\nreturn {\n...queries,\nuseArchiveTask: () => 1,"));
    assert!(source.ends_with("/** What `createTasksHooks` returns. */\nexport type TasksHooks = ReturnType<typeof createTasksHooks>;"));

    let without_directive =
        tanstack_hooks_module_source(&plan, &REACT_LIKE, &hooks, None, &units_imports);

    assert!(without_directive.starts_with("import { type InfiniteData"));

    Ok(())
}

#[test]
fn a_framework_writes_its_queries_units_and_an_index_that_names_them_and_the_runtime() {
    let with_units = FrontModuleSources {
        queries: "queries source".to_owned(),
        units: Some("hooks source".to_owned()),
    };
    let runtime = runtime_indexed_module(&FRONT_RUNTIME_TYPE_NAMES, &[ITEMS_OF]);
    let files = front_module_files(
        &REACT_LIKE,
        &with_units,
        runtime.clone(),
        ImportSpecifierStyle::Js,
    );
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();

    assert_eq!(paths, ["queries.ts", "hooks.ts", "index.ts"]);
    assert_eq!(files[0].contents, "queries source\n");
    assert_eq!(
        files[2].contents,
        "export * from \"./hooks.js\";\nexport * from \"./queries.js\";\nexport type { PlainHeaders, WithPlainHeaders } from \"./query-runtime.js\";\nexport { itemsOf } from \"./query-runtime.js\";\n"
    );

    let without_units = FrontModuleSources {
        queries: "queries source".to_owned(),
        units: None,
    };
    let bare = front_module_files(
        &REACT_LIKE,
        &without_units,
        runtime_indexed_module(&FRONT_RUNTIME_TYPE_NAMES, &[]),
        ImportSpecifierStyle::Extensionless,
    );

    assert_eq!(bare.len(), 2);
    assert_eq!(
        bare[1].contents,
        "export * from \"./queries\";\nexport type { PlainHeaders, WithPlainHeaders } from \"./query-runtime\";\n"
    );
}

const HOSTILE_PATH: &str = "../a\"; x(); //";
const HOSTILE_LITERAL: &str = r#""../a\"; x(); //""#;

#[test]
fn a_link_path_with_a_quote_stays_inside_every_import_literal() -> TestResult {
    let plan = plan_of("tasks")?;
    let queries_imports = QueriesImports {
        client: HOSTILE_PATH.to_owned(),
        runtime: HOSTILE_PATH.to_owned(),
    };
    let units_imports = UnitsImports {
        client: HOSTILE_PATH.to_owned(),
        queries: HOSTILE_PATH.to_owned(),
        runtime: HOSTILE_PATH.to_owned(),
    };
    let hooks = TanstackHooks {
        module: "@tanstack/react-query",
        extra_imports: stub_extra_imports,
        unit_sources: stub_unit_sources,
    };
    let fetch_options = FetchQueriesOptions {
        errors: FrontErrors::Throw,
    };
    let sources = [
        tanstack_queries_module_source(
            &plan,
            TANSTACK_OPTIONS,
            "tasks",
            &queries_imports,
            &ADAPTER,
        ),
        fetch_queries_module_source(&plan, fetch_options, &queries_imports),
        tanstack_hooks_module_source(&plan, &REACT_LIKE, &hooks, None, &units_imports),
    ];

    for source in sources {
        assert!(
            source.contains(&format!("from {HOSTILE_LITERAL};")),
            "{source}"
        );
        assert!(!source.contains(&format!("from \"{HOSTILE_PATH}\"")));
    }

    Ok(())
}
