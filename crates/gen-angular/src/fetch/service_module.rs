//! The `service.ts` of one api for plain fetch: the `<Api>Api` service, provided by
//! `provide<Api>Api(config)`, whose client sends through the app's `HttpClient`, and per
//! operation a member: a query returns a reader built on Angular's `resource()`, which reads when
//! its request changes and aborts when its injector is destroyed and on a request change, and
//! never reads during server rendering unless given a `transferId`; it has no cache, so a write
//! refreshes nothing and `refetch` reads again. A mutation member sends one idempotency key per
//! `mutate`, kept across the retries its `retry` option asks for.

use seampact_family_fetch_client::texts;
use seampact_family_front_queries::{
    AS_ERROR_SOURCE, MUTATE_OUTCOME_TYPE, REQUIRED_CALL_TYPE, ReactiveCells,
    caller_options_parameter, cells_mutation_source, constant_case, is_retryable_source,
    mutation_caller_options_source, operation_type, plan_forms,
};
use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_json::stringify_json;
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::FrontErrors;

/// The members of the service the operations' members sit beside, so no operation takes one of
/// their names.
pub const SERVICE_OWN_MEMBERS: [&str; 2] = ["client", "queries"];

const QUERY_STATE_TYPES: &str = include_str!("../query_state_types.ts.in");

const MUTATION_STATE_TYPES_BODY: &str = r"/**
 * What a mutation member returns: `mutate` sends a request and resolves to its own outcome, never rejecting; the
 * signals show the latest call.
 */
export interface MutationState<Request, Data, Failure> {
readonly mutate: (request: Request) => Promise<MutateOutcome<Data, Failure>>;
readonly isPending: Signal<boolean>;
readonly error: Signal<Failure | undefined>;
readonly data: Signal<Data | undefined>;
}";

// The request is compared by its key, so a new object with the same members reads nothing. On the
// server the request stays absent, so `resource()` stays idle, unless the caller opts in with a
// `transferId`.
const FETCH_READER_SOURCE: &str = include_str!("../fetch_reader.ts.in");

fn mutation_state_types() -> String {
    format!(
        "{MUTATE_OUTCOME_TYPE}\n\n{MUTATION_STATE_TYPES_BODY}\n\n{}",
        mutation_caller_options_source("member")
    )
}

fn fetch_mutation_source() -> String {
    cells_mutation_source(&ReactiveCells {
        function_name: "fetchMutation",
        member_name_parameter: "memberName",
        cell_constructor: "signal",
        write: |cell, value| format!("{cell}.set({value});"),
    })
}

/// The specifiers `service.ts` imports the client, the queries module, the runtime and the
/// `HttpClient` fetch from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceImports {
    /// The client module.
    pub client: String,
    /// The queries module.
    pub queries: String,
    /// The front runtime.
    pub runtime: String,
    /// The `HttpClient` fetch module.
    pub http_client_fetch: String,
}

/// The source of `service.ts`.
#[must_use]
pub fn service_module_source(
    plan: &QueryPlan,
    errors: FrontErrors,
    imports: &ServiceImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);
    let throws_errors = errors == FrontErrors::Throw;
    let mut queries_names: Vec<String> = vec![format!("create{api}Queries")];

    if throws_errors && forms.mutation {
        queries_names.push("isContractError".to_owned());
    }

    queries_names.extend([
        "type AnyOperationTypes".to_owned(),
        format!("type {api}Operations"),
        format!("type {api}Queries"),
    ]);

    let mut angular_names: Vec<&str> = Vec::new();

    if forms.query {
        angular_names.push("computed");
    }

    angular_names.extend(["inject", "InjectionToken"]);

    if forms.query {
        angular_names.extend(["Injector", "PLATFORM_ID"]);
    }

    angular_names.push("type Provider");

    if forms.query {
        angular_names.push("resource");
    }

    angular_names.push("type Signal");

    if forms.mutation {
        angular_names.push("signal");
    }

    let members: Vec<String> = plan
        .operations
        .iter()
        .map(|operation| member_source(operation, api))
        .collect();
    let config_token = format!("{}_API_CONFIG", constant_case(api));
    let mut import_lines: Vec<String> = Vec::new();

    if forms.query {
        import_lines.push(r#"import { isPlatformServer } from "@angular/common";"#.to_owned());
    }

    import_lines.extend([
        r#"import { HttpClient } from "@angular/common/http";"#.to_owned(),
        format!(
            "import {{ {} }} from \"@angular/core\";",
            angular_names.join(", ")
        ),
        import_statement(
            ImportClause::Named("type Client, createClient"),
            &imports.client,
        ),
        import_statement(
            ImportClause::Named("httpClientFetch"),
            &imports.http_client_fetch,
        ),
        import_statement(
            ImportClause::Named(&queries_names.join(", ")),
            &imports.queries,
        ),
    ]);

    if forms.query {
        import_lines.push(import_statement(
            ImportClause::Named("keyRequest"),
            &imports.runtime,
        ));
    }

    let mut parts = vec![import_lines.join("\n")];

    if forms.query {
        parts.push(QUERY_STATE_TYPES.to_owned());
    }

    if forms.mutation {
        parts.push(mutation_state_types());
    }

    if forms.timeout {
        parts.push(REQUIRED_CALL_TYPE.to_owned());
    }

    if forms.mutation {
        parts.push(AS_ERROR_SOURCE.to_owned());
        parts.push(is_retryable_source(throws_errors));
    }

    if forms.query {
        parts.push(FETCH_READER_SOURCE.to_owned());
    }

    if forms.mutation {
        parts.push(fetch_mutation_source());
    }

    parts.push(format!(
        "/** The settings of `{api}Api`: the client's, without `fetch`, which is the app's `HttpClient`. */\nexport type {api}ApiConfig = Omit<Parameters<typeof createClient>[0], \"fetch\">;\n\n/** The token `provide{api}Api` sets the config under. */\nexport const {config_token} = new InjectionToken<{api}ApiConfig>({});\n\n/** The providers of `{api}Api`, to list in the app's or a route's providers beside `provideHttpClient()`. */\nexport function provide{api}Api(config: {api}ApiConfig): Provider[] {{\nreturn [\n{{ provide: {config_token}, useValue: config }},\n{{ provide: {api}Api, useFactory: () => new {api}Api() }},\n];\n}}",
        string_literal(&format!("{api}ApiConfig"))
    ));
    parts.push(format!(
        "/**\n * The api's client over the app's `HttpClient`, the fetchers of `create{api}Queries`, and a member per operation.\n * Inject it with `inject({api}Api)` once `provide{api}Api` is listed; call a query member in an injection context\n * (a field initializer) or pass its `injector`.\n */\nexport class {api}Api {{\nreadonly client: Client;\nreadonly queries: {api}Queries;\n\nconstructor() {{\nconst config = inject({config_token});\n\nthis.client = createClient({{ ...config, fetch: httpClientFetch(inject(HttpClient)) }});\nthis.queries = create{api}Queries(this.client, config.idempotencyKey === undefined ? {{}} : {{ idempotencyKey: config.idempotencyKey }});\n}}\n\n{}\n}}",
        members.join("\n\n")
    ));

    parts.join("\n\n")
}

fn member_source(operation: &QueryOperation, api: &str) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    // A required options object is read directly, an optional one through `?.`.
    let read = if operation.needs_timeout {
        "options."
    } else {
        "options?."
    };

    if operation.form == QueryForm::Mutation {
        let options_parameter =
            caller_options_parameter(operation, &format!("MutationCallerOptions<{types}>"));

        return format!(
            "{}({options_parameter}): MutationState<{types}[\"request\"], {types}[\"data\"], {types}[\"error\"]> {{\nreturn fetchMutation({}, (request: {types}[\"request\"], attempt: object) => this.queries.{}({read}call).fetcher(request, attempt), {read}retry ?? 0);\n}}",
            property_key(&names.base),
            string_literal(&names.base),
            names.options
        );
    }

    let filled = stringify_json(&texts(&operation.filled_header_keys));
    let options_parameter =
        caller_options_parameter(operation, &format!("QueryCallerOptions<{types}>"));

    format!(
        "{}(request: () => {types}[\"request\"] | null, {options_parameter}): QueryReader<{types}[\"data\"], {types}[\"error\"]> {{\nreturn fetchReader(\nrequest,\n(current) => JSON.stringify([keyRequest(current, {filled})]),\n(current, signal) => this.queries.{}(current, {read}call).fetcher(signal),\n{{ injector: {read}injector, transferId: {read}transferId }},\n);\n}}",
        property_key(&names.base),
        names.options
    )
}
