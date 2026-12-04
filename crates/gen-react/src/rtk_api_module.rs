//! The `api.ts` of one api for RTK Query (ADR 0021 "RTK Query"): `create<Api>Api(client,
//! settings?)` over `createApi` and `fakeBaseQuery`, an endpoint per operation whose `queryFn`
//! calls the client with RTK's signal, resource types as tags. The store holds plain values
//! only: a failure is returned as a plain `{ error }` discriminated by `kind`, and
//! `toContractError` turns a `contract` one back into the client's class. RTK's hooks
//! unsubscribe on unmount and never abort a request, and a mutation over `fakeBaseQuery` has no
//! retry: each call draws a new idempotency key. A mutation invalidates its resource's tags on
//! success only; the infinite query of an operation is its `<op>Pages` endpoint
//! (`use<Op>PagesInfiniteQuery`). An endpoint whose method requires a timeout takes `{ request,
//! call }`, its cache key read from the request alone; an optional timeout has no place in
//! RTK's hooks and is not passed.

use std::collections::HashSet;

use seampact_family_front_queries::{
    ErrorMember, QueriesImports, next_page_constant_name, next_page_constants, operation_type,
    operation_types_source, plan_forms,
};
use seampact_family_typescript::{property_key, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::refusal_code::NAMES_COLLISION;
use seampact_plan::target_options::{FrontErrors, InvalidateMode};
use seampact_target::Refusal;

use crate::options::ReactQueryOptions;

const HOOKS_MODULE: &str = "@reduxjs/toolkit/query/react";
const CORE_MODULE: &str = "@reduxjs/toolkit/query";
const PAGES_SUFFIX: &str = "Pages";

// Distributed over the failure union, so a value narrowed to one operation keeps its operation's
// failure type.
const TO_CONTRACT_ERROR: &str = "/** The client's `ContractError` of a `contract` failure, as the client would have thrown it (headers as a plain record). */\nexport function toContractError<Failure extends ContractFailure<string, unknown>>(failure: Failure): Failure extends ContractFailure<infer Operation extends string, infer Declared> ? ContractError<Operation, Declared> : never;\nexport function toContractError(failure: ContractFailure<string, unknown>): ContractError<string, unknown> {\nreturn new ContractError(failure.operation, failure.failure);\n}";

const TIMED_ARG_TYPE: &str = "/** The argument of an endpoint whose client method requires a timeout: the request and the call options. */\nexport interface TimedArg<Operation extends AnyOperationTypes> {\nreadonly request: Operation[\"request\"];\nreadonly call: Omit<Operation[\"call\"], \"signal\">;\n}";

const CACHE_KEY_MEMBER: &str = "\nserializeQueryArgs: ({ queryArgs, endpointDefinition, endpointName }) => defaultSerializeQueryArgs({ queryArgs: queryArgs.request, endpointDefinition, endpointName }),";

/// Whether the module carries RTK's React hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RtkHooks {
    /// The module imports RTK's React entry point.
    Hooks,
    /// The module imports RTK's core entry point.
    NoHooks,
}

/// The source of `api.ts`.
pub(crate) fn api_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    reducer_path: &str,
    hooks: RtkHooks,
    imports: &QueriesImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);
    let throws_errors = options.errors == FrontErrors::Throw;
    let mut runtime_names: Vec<&str> = if throws_errors {
        vec![
            "type ContractFailure",
            "type FailureOf",
            "type SuccessOf",
            "settleForStore",
        ]
    } else {
        vec!["settleAsData"]
    };

    if forms.idempotency {
        runtime_names.extend(["idempotencyKeyGenerator", "withIdempotencyKey"]);
    }

    if forms.infinite {
        runtime_names.extend(["type NextPageRule", "nextPageRequest"]);
    }

    runtime_names.extend([
        "type ClientResult",
        "type PlainRejection",
        "type WithPlainHeaders",
    ]);

    let mut client_names = vec!["type Client"];

    if throws_errors {
        client_names.push("ContractError");
    }

    let with_hooks = hooks == RtkHooks::Hooks;
    let mut rtk_names = vec!["createApi"];

    if plan
        .operations
        .iter()
        .any(|operation| operation.form == QueryForm::Query && operation.needs_timeout)
    {
        rtk_names.push("defaultSerializeQueryArgs");
    }

    rtk_names.push("fakeBaseQuery");

    let rtk_module = if with_hooks {
        HOOKS_MODULE
    } else {
        CORE_MODULE
    };
    let mut parts: Vec<String> = Vec::new();

    if with_hooks && let Some(directive) = options.client_directive() {
        parts.push(directive.to_owned());
    }

    parts.push(
        [
            format!(
                "import {{ {} }} from \"{rtk_module}\";",
                rtk_names.join(", ")
            ),
            format!(
                "import {{ {} }} from \"{}\";",
                client_names.join(", "),
                imports.client
            ),
            format!(
                "import {{ {} }} from \"{}\";",
                runtime_names.join(", "),
                imports.runtime
            ),
        ]
        .join("\n"),
    );
    parts.push(operation_types_source(
        api,
        &plan.operations,
        options.errors,
        ErrorMember::StoreWide,
    ));
    parts.push(failure_type_source(plan, throws_errors));

    if throws_errors {
        parts.push(TO_CONTRACT_ERROR.to_owned());
    }

    if forms.timeout {
        parts.push(TIMED_ARG_TYPE.to_owned());
    }

    parts.push(format!(
        "/** The api settings: the store slice's `reducerPath` (the api id by default), and `idempotencyKey`, which replaces `crypto.randomUUID` as the idempotency key generator. */\nexport interface {api}ApiSettings {{\nreadonly reducerPath?: string;\nreadonly idempotencyKey?: () => string;\n}}"
    ));
    parts.push(format!(
        "const DEFAULT_REDUCER_PATH = {};",
        string_literal(reducer_path)
    ));
    parts.extend(next_page_constants(&plan.operations));
    parts.push(factory_source(plan, options, forms.idempotency));

    parts.join("\n\n")
}

// `fakeBaseQuery` types one error for the whole api: the union over the operations,
// discriminated by `kind`.
fn failure_type_source(plan: &QueryPlan, throws_errors: bool) -> String {
    let api = &plan.api_name;

    if !throws_errors {
        return format!(
            "/** The plain error of every endpoint: a network failure, a timeout or an abort; declared errors are data. */\nexport type {api}Failure = PlainRejection;"
        );
    }

    let mut failures: Vec<String> = plan
        .operations
        .iter()
        .map(|operation| {
            format!(
                "| ContractFailure<{}, WithPlainHeaders<FailureOf<MethodResult<Client[{}]>>>>",
                string_literal(operation.operation_id.as_str()),
                string_literal(&operation.names.base)
            )
        })
        .collect();

    failures.push("| PlainRejection".to_owned());

    format!(
        "/** The plain error of every endpoint: a declared error or an unexpected answer (`contract`), or a network failure, a timeout or an abort (`rejection`). */\nexport type {api}Failure =\n{};",
        failures.join("\n")
    )
}

fn factory_source(plan: &QueryPlan, options: &ReactQueryOptions, has_idempotency: bool) -> String {
    let api = &plan.api_name;
    let endpoints: Vec<String> = plan
        .operations
        .iter()
        .flat_map(|operation| endpoint_sources(operation, api, options))
        .collect();
    let idempotency = if has_idempotency {
        "const drawIdempotencyKey = idempotencyKeyGenerator(settings.idempotencyKey);\n\n"
    } else {
        ""
    };
    let tag_types = if plan.resources.is_empty() {
        String::new()
    } else {
        let types: Vec<String> = plan
            .resources
            .iter()
            .map(|resource| string_literal(resource))
            .collect();

        format!("tagTypes: [{}],\n", types.join(", "))
    };

    format!(
        "/** The RTK Query api over `client`: an endpoint per operation, the hooks keeping RTK's own names. */\nexport function create{api}Api(client: Client, settings: {api}ApiSettings = {{}}) {{\n{idempotency}return createApi({{\nreducerPath: settings.reducerPath ?? DEFAULT_REDUCER_PATH,\nbaseQuery: fakeBaseQuery<{api}Failure>(),\n{tag_types}endpoints: (build) => ({{\n{}\n}}),\n}});\n}}\n\n/** What `create{api}Api` returns. */\nexport type {api}Api = ReturnType<typeof create{api}Api>;",
        endpoints.join("\n\n")
    )
}

fn endpoint_sources(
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

fn arg_type(operation: &QueryOperation, types: &str) -> String {
    if operation.needs_timeout {
        format!("TimedArg<{types}>")
    } else {
        format!("{types}[\"request\"]")
    }
}

fn request_of(operation: &QueryOperation, arg: &str) -> String {
    if operation.needs_timeout {
        format!("{arg}.request")
    } else {
        arg.to_owned()
    }
}

fn call_of(operation: &QueryOperation, arg: &str) -> String {
    if operation.needs_timeout {
        format!("{{ ...{arg}.call, signal }}")
    } else {
        "{ signal }".to_owned()
    }
}

fn settled(operation: &QueryOperation, call: &str, options: &ReactQueryOptions) -> String {
    if options.errors == FrontErrors::Data {
        format!("settleAsData({call})")
    } else {
        format!(
            "settleForStore({}, {call})",
            string_literal(operation.operation_id.as_str())
        )
    }
}

fn provides_tags_member(operation: &QueryOperation) -> String {
    match &operation.resource {
        None => String::new(),
        Some(resource) => format!("\nprovidesTags: [{}],", string_literal(resource)),
    }
}

fn invalidates_tags_member(operation: &QueryOperation) -> String {
    match &operation.resource {
        None => String::new(),
        Some(resource) => format!(
            "\ninvalidatesTags: (_result, error) => (error === undefined ? [{}] : []),",
            string_literal(resource)
        ),
    }
}

fn cache_key_member(operation: &QueryOperation) -> &'static str {
    if operation.needs_timeout {
        CACHE_KEY_MEMBER
    } else {
        ""
    }
}

fn query_source(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let call = format!(
        "client.{}({}, {})",
        names.base,
        request_of(operation, "arg"),
        call_of(operation, "arg")
    );

    format!(
        "{}: build.query<{types}[\"data\"], {}>({{\nqueryFn: (arg, {{ signal }}) => {},{}{}\n}}),",
        property_key(&names.base),
        arg_type(operation, &types),
        settled(operation, &call, options),
        provides_tags_member(operation),
        cache_key_member(operation)
    )
}

fn infinite_source(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> String {
    let names = &operation.names;

    if names.infinite.is_none() {
        return String::new();
    }

    let types = operation_type(operation, api);
    let first_request = request_of(operation, "queryArg");
    let call = format!(
        "client.{}(pageParam ?? {first_request}, {})",
        names.base,
        call_of(operation, "queryArg")
    );

    format!(
        "{}: build.infiniteQuery<{types}[\"data\"], {}, {types}[\"request\"] | null>({{\ninfiniteQueryOptions: {{\ninitialPageParam: null,\ngetNextPageParam: (lastPage, _pages, lastPageParam, _pageParams, queryArg) => nextPageRequest({}, lastPageParam ?? {first_request}, lastPage),\n}},\nqueryFn: ({{ queryArg, pageParam }}, {{ signal }}) => {},{}{}\n}}),",
        property_key(&pages_endpoint_name(operation)),
        arg_type(operation, &types),
        next_page_constant_name(operation),
        settled(operation, &call, options),
        provides_tags_member(operation),
        cache_key_member(operation)
    )
}

fn pages_endpoint_name(operation: &QueryOperation) -> String {
    format!("{}{PAGES_SUFFIX}", operation.names.base)
}

/// The refusals of an infinite query whose `<op>Pages` endpoint is another operation's endpoint.
pub(crate) fn refuse_pages_endpoint_collisions(plan: &QueryPlan) -> Vec<Refusal> {
    let endpoint_names: HashSet<&str> = plan
        .operations
        .iter()
        .map(|operation| operation.names.base.as_str())
        .collect();

    plan.operations
        .iter()
        .filter_map(|operation| {
            let pages = pages_endpoint_name(operation);

            if operation.names.infinite.is_none() || !endpoint_names.contains(pages.as_str()) {
                return None;
            }

            Some(
                Refusal::new(
                    NAMES_COLLISION,
                    format!(
                        "The RTK Query endpoint '{pages}', the infinite query of the operation '{}', is already the endpoint of another operation.",
                        operation.operation_id.as_str()
                    ),
                    "Rename one of the two operations in the contract so that their generated names differ, or set 'infinite: off'.",
                )
                .with_member("")
                .with_operation(Some(operation.operation_id.clone())),
            )
        })
        .collect()
}

fn mutation_source(operation: &QueryOperation, api: &str, options: &ReactQueryOptions) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let request = request_of(operation, "arg");
    let keyed = match &operation.idempotency_header_key {
        None => request,
        Some(header_key) => format!(
            "withIdempotencyKey({request}, {}, drawIdempotencyKey)",
            string_literal(header_key)
        ),
    };
    let call = format!(
        "client.{}({keyed}, {})",
        names.base,
        call_of(operation, "arg")
    );
    let tags = if options.invalidate == InvalidateMode::Resource {
        invalidates_tags_member(operation)
    } else {
        String::new()
    };

    format!(
        "{}: build.mutation<{types}[\"data\"], {}>({{\nqueryFn: (arg, {{ signal }}) => {},{tags}\n}}),",
        property_key(&names.base),
        arg_type(operation, &types),
        settled(operation, &call, options)
    )
}
