//! The server-safe `queries.ts` of one api for SWR (ADR 0021 "SWR"): the types each operation
//! reads from the client and `create<Api>Queries`, which returns `keys` and, per operation, the
//! `{ key, fetcher }` pair `preload`, an `SWRConfig` `fallback` and the hooks read. It imports
//! SWR's types only, so a server component prefetches with it.

use seampact_family_front_queries::{
    CONTRACT_ERROR_GUARD, ErrorMember, PlanForms, QueriesImports, REQUIRED_CALL_TYPE,
    constant_case_of, keys_object_source, next_page_constant_name, next_page_constants,
    operation_type, operation_types_source, plan_forms, resource_type_source, result_expression,
    settings_type_source,
};
use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::FrontErrors;

use crate::options::ReactQueryOptions;

const CALL_MEMBER: &str = "readonly call?: Operation[\"call\"]";

const MUTATION_KEY_TYPE: &str = "/** The key of a mutation: the api and the operation, outside every resource, so a write never revalidates it. */\nexport type MutationKey = readonly [string, string];";

const PAGE_KEY_TYPE: &str = "/** The key of one page of an infinite query: the infinite query's key and the page's request. */\nexport type PageKey<Operation extends AnyOperationTypes> = readonly [infiniteKey: readonly unknown[], pageRequest: Operation[\"request\"]];";

const FACTORY_COMMENT: &str = "/**\n * The api's keys and, per operation, the `{ key, fetcher }` of its query, the `{ getKey, fetcher, hasNextPage }` of its\n * infinite query or the `{ key, fetcher }` of its mutation over `client`, for `preload`, a `fallback` and the\n * hooks. SWR passes no abort signal: a query's request runs to its end.\n */";

/// The source of `queries.ts`.
pub(crate) fn queries_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    root: &str,
    imports: &QueriesImports,
) -> String {
    let api = &plan.api_name;
    let operations = &plan.operations;
    let forms = plan_forms(plan);
    let throws_errors = options.errors == FrontErrors::Throw;
    let mut runtime_names: Vec<&str> = if throws_errors {
        vec!["type FailureOf", "type SuccessOf", "successOrThrow"]
    } else {
        vec!["withPlainHeaders"]
    };

    if forms.idempotency {
        runtime_names.extend(["idempotencyKeyGenerator", "withIdempotencyKey"]);
    }

    runtime_names.push("keyRequest");

    if forms.infinite {
        runtime_names.extend(["type NextPageRule", "PageRequests"]);
    }

    runtime_names.extend(["type ClientResult", "type WithPlainHeaders"]);

    let mut client_names = vec!["type Client"];

    if throws_errors {
        client_names.push("ContractError");
    }

    let mut import_lines: Vec<String> = Vec::new();

    if forms.query {
        import_lines.push("import type { SWRConfiguration } from \"swr\";".to_owned());
    }

    if forms.infinite {
        import_lines
            .push("import type { SWRInfiniteConfiguration } from \"swr/infinite\";".to_owned());
    }

    if forms.mutation {
        import_lines
            .push("import type { SWRMutationConfiguration } from \"swr/mutation\";".to_owned());
    }

    import_lines.push(import_statement(
        ImportClause::Named(&client_names.join(", ")),
        &imports.client,
    ));
    import_lines.push(import_statement(
        ImportClause::Named(&runtime_names.join(", ")),
        &imports.runtime,
    ));

    let mut parts = vec![
        import_lines.join("\n"),
        operation_types_source(api, operations, options.errors, ErrorMember::PerOperation),
    ];

    if throws_errors {
        parts.push(CONTRACT_ERROR_GUARD.to_owned());
    }

    parts.push(caller_config_types_source(forms));
    parts.push(settings_type_source(api));
    parts.push(resource_type_source(plan));
    parts.push(format!("const ROOT = {};", string_literal(root)));
    parts.extend(next_page_constants(operations));
    parts.extend(page_requests_constants(plan));
    parts.push(factory_source(plan, options, forms.idempotency));

    parts.join("\n\n")
}

fn caller_config_types_source(forms: PlanForms) -> String {
    let mut sources: Vec<String> = Vec::new();

    if forms.query {
        sources.push(format!(
            "/** The caller's `useSWR` configuration; `call` passes the client's call options. */\nexport type QueryCallerConfig<Operation extends AnyOperationTypes> = SWRConfiguration<Operation[\"data\"], Operation[\"error\"]> & {{\n{CALL_MEMBER};\n}};"
        ));
    }

    if forms.infinite {
        sources.push(format!(
            "/** The caller's `useSWRInfinite` configuration; the pages follow the contract's page facts. */\nexport type InfiniteCallerConfig<Operation extends AnyOperationTypes> = SWRInfiniteConfiguration<Operation[\"data\"], Operation[\"error\"]> & {{\n{CALL_MEMBER};\n}};"
        ));
        sources.push(PAGE_KEY_TYPE.to_owned());
    }

    if forms.mutation {
        sources.push(MUTATION_KEY_TYPE.to_owned());
        sources.push(format!(
            "/** The caller's `useSWRMutation` configuration; its `onSuccess` runs after the generated refresh. */\nexport type MutationCallerConfig<Operation extends AnyOperationTypes> = SWRMutationConfiguration<Operation[\"data\"], Operation[\"error\"], MutationKey, Operation[\"request\"]> & {{\n{CALL_MEMBER};\n}};"
        ));
    }

    sources.push(REQUIRED_CALL_TYPE.to_owned());

    sources.join("\n\n")
}

fn factory_source(plan: &QueryPlan, options: &ReactQueryOptions, has_idempotency: bool) -> String {
    let api = &plan.api_name;
    let members: Vec<String> = plan
        .operations
        .iter()
        .flat_map(|operation| member_sources(operation, api, options))
        .collect();
    let (setup, settings_parameter) = if has_idempotency {
        (
            "const drawIdempotencyKey = idempotencyKeyGenerator(settings.idempotencyKey);\n\n",
            "settings",
        )
    } else {
        ("", "_settings")
    };

    format!(
        "{FACTORY_COMMENT}\nexport function create{api}Queries(client: Client, {settings_parameter}: {api}QueriesSettings = {{}}) {{\n{setup}{}\n\nreturn {{\nkeys,\n{},\n}};\n}}\n\n/** What `create{api}Queries` returns. */\nexport type {api}Queries = ReturnType<typeof create{api}Queries>;",
        keys_object_source(plan, None),
        members.join(",\n\n")
    )
}

fn page_requests_name(operation: &QueryOperation) -> String {
    format!("{}_PAGE_REQUESTS", constant_case_of(operation))
}

fn page_requests_constants(plan: &QueryPlan) -> Vec<String> {
    plan.operations
        .iter()
        .filter(|operation| operation.names.infinite.is_some())
        .map(|operation| {
            format!(
                "/** The request each page of the infinite query of `{}` was read with. */\nconst {} = new PageRequests<{}[\"request\"]>();",
                operation.names.base,
                page_requests_name(operation),
                operation_type(operation, &plan.api_name)
            )
        })
        .collect()
}

fn member_sources(
    operation: &QueryOperation,
    api: &str,
    options: &ReactQueryOptions,
) -> Vec<String> {
    if operation.form == QueryForm::Mutation {
        return vec![mutation_source(operation, api, options)];
    }

    let plain = query_source(operation, api, options);

    if operation.names.infinite.is_none() {
        return vec![plain];
    }

    vec![plain, infinite_source(operation, api, options)]
}

fn call_parameter(operation: &QueryOperation, types: &str) -> String {
    if operation.needs_timeout {
        format!("call: {types}[\"call\"]")
    } else {
        format!("call?: {types}[\"call\"]")
    }
}

fn query_source(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let call = format!("await client.{}(request, call)", names.base);

    format!(
        "{}(request: {types}[\"request\"], {}) {{\nreturn {{\nkey: keys.{}(request),\nfetcher: async (): Promise<{types}[\"data\"]> => {},\n}};\n}}",
        property_key(&names.options),
        call_parameter(operation, &types),
        names.base,
        result_expression(operation, &call, options.errors)
    )
}

fn mutation_source(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let request = match &operation.idempotency_header_key {
        None => "arg".to_owned(),
        Some(header_key) => format!(
            "withIdempotencyKey(arg, {}, drawIdempotencyKey)",
            string_literal(header_key)
        ),
    };
    let call = format!("await client.{}({request}, call)", names.base);

    format!(
        "{}({}) {{\nconst key: MutationKey = [ROOT, {}];\n\nreturn {{\nkey,\nfetcher: async (_key: MutationKey, {{ arg }}: {{ readonly arg: {types}[\"request\"] }}): Promise<{types}[\"data\"]> => {},\n}};\n}}",
        property_key(&names.options),
        call_parameter(operation, &types),
        string_literal(operation.operation_id.as_str()),
        result_expression(operation, &call, options.errors)
    )
}

fn infinite_source(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> String {
    let names = &operation.names;
    let Some(infinite) = &names.infinite else {
        return String::new();
    };

    let types = operation_type(operation, api);
    let pages = page_requests_name(operation);
    let next_page = next_page_constant_name(operation);
    let call = format!("await client.{}(pageRequest, call)", names.base);

    format!(
        "{}(request: {types}[\"request\"], {}) {{\nconst pageKey = (pageRequest: {types}[\"request\"]): PageKey<{types}> => [keys.{}(request), pageRequest];\nconst getKey = (index: number, previousPage: {types}[\"data\"] | null): PageKey<{types}> | null => {{\nif (index === 0) return pageKey(request);\n\nif (previousPage === null) return null;\n\nconst next = {pages}.nextAfter({next_page}, previousPage);\n\nreturn next === undefined ? null : pageKey(next);\n}};\nconst hasNextPage = (pages: readonly {types}[\"data\"][] | undefined): boolean => {{\nconst lastPage = pages?.at(-1);\n\nreturn lastPage !== undefined && {pages}.nextAfter({next_page}, lastPage) !== undefined;\n}};\n\nreturn {{\ngetKey,\nhasNextPage,\nfetcher: async ([, pageRequest]: PageKey<{types}>): Promise<{types}[\"data\"]> => {pages}.remember({}, pageRequest),\n}};\n}}",
        property_key(&infinite.options),
        call_parameter(operation, &types),
        infinite.key,
        result_expression(operation, &call, options.errors)
    )
}
