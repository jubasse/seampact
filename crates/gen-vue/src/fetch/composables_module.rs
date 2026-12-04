//! The `composables.ts` of one api for plain fetch: `create<Api>Composables` returns the members
//! of `create<Api>Queries` plus, per operation, a composable built on Vue's `ref` and `watch`
//! alone. A query composable reads when its component mounts (at once outside a component) and
//! when its request changes, and aborts when its scope is disposed and on a request change; it
//! never reads on the server; it has no cache, so a write refreshes nothing and `refetch` reads
//! again. A mutation composable sends one idempotency key per `mutate`, kept across the retries
//! its `retry` option asks for.

use seampact_family_fetch_client::texts;
use seampact_family_front_queries::{
    AS_ERROR_SOURCE, MUTATE_OUTCOME_TYPE, REQUIRED_CALL_TYPE, ReactiveCells, UnitsImports,
    caller_options_parameter, cells_mutation_source, is_retryable_source,
    mutation_caller_options_source, operation_type, plan_forms,
};
use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_json::stringify_json;
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::FrontErrors;

const QUERY_STATE_TYPES: &str = include_str!("../query_state_types.ts.in");

const MUTATION_STATE_TYPES_BODY: &str = r"/**
 * What a mutation composable returns: `mutate` sends a request and resolves to its own outcome, never rejecting; the
 * refs show the latest call.
 */
export interface MutationState<Request, Data, Failure> {
readonly mutate: (request: Request) => Promise<MutateOutcome<Data, Failure>>;
readonly isPending: Readonly<Ref<boolean>>;
readonly error: Readonly<Ref<Failure | undefined>>;
readonly data: Readonly<Ref<Data | undefined>>;
}";

// One read at a time: a new read aborts the previous one, whose answer is then dropped. In a
// component the first read waits for `onMounted`, which never runs on the server, so server
// rendering sends nothing.
const USE_FETCH_QUERY_SOURCE: &str = include_str!("../use_fetch_query.ts.in");

fn mutation_state_types() -> String {
    format!(
        "{MUTATE_OUTCOME_TYPE}\n\n{MUTATION_STATE_TYPES_BODY}\n\n{}",
        mutation_caller_options_source("composable")
    )
}

fn use_fetch_mutation_source() -> String {
    cells_mutation_source(&ReactiveCells {
        function_name: "useFetchMutation",
        member_name_parameter: "composableName",
        cell_constructor: "shallowRef",
        write: |cell, value| format!("{cell}.value = {value};"),
    })
}

fn composable_source(operation: &QueryOperation, api: &str) -> String {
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
            "{}: ({options_parameter}): MutationState<{types}[\"request\"], {types}[\"data\"], {types}[\"error\"]> =>\nuseFetchMutation({}, (request: {types}[\"request\"], attempt: object) => queries.{}({read}call).fetcher(request, attempt), {read}retry ?? 0),",
            property_key(&names.hook),
            string_literal(&names.hook),
            names.options
        );
    }

    let filled = stringify_json(&texts(&operation.filled_header_keys));
    let options_parameter =
        caller_options_parameter(operation, &format!("QueryCallerOptions<{types}>"));

    format!(
        "{}: (request: MaybeRefOrGetter<{types}[\"request\"] | null>, {options_parameter}): QueryState<{types}[\"data\"], {types}[\"error\"]> =>\nuseFetchQuery(\nrequest,\n(current) => JSON.stringify([keyRequest(current, {filled})]),\n(current, signal) => queries.{}(current, {read}call).fetcher(signal),\n),",
        property_key(&names.hook),
        names.options
    )
}

/// The source of `composables.ts`; `imports` holds the specifiers of the client, the queries
/// module and the runtime.
#[must_use]
pub fn composables_module_source(
    plan: &QueryPlan,
    errors: FrontErrors,
    imports: &UnitsImports,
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
        format!("type {api}QueriesSettings"),
    ]);

    let mut vue_names: Vec<&str> = Vec::new();

    if forms.query {
        vue_names.extend([
            "computed",
            "getCurrentInstance",
            "getCurrentScope",
            "type MaybeRefOrGetter",
            "onMounted",
            "onScopeDispose",
        ]);
    }

    vue_names.extend(["type Ref", "shallowRef"]);

    if forms.query {
        vue_names.extend(["toValue", "watch"]);
    }

    let composables: Vec<String> = plan
        .operations
        .iter()
        .map(|operation| composable_source(operation, api))
        .collect();
    let mut import_lines = vec![
        format!("import {{ {} }} from \"vue\";", vue_names.join(", ")),
        import_statement(ImportClause::TypeNamed("Client"), &imports.client),
        import_statement(
            ImportClause::Named(&queries_names.join(", ")),
            &imports.queries,
        ),
    ];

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

    parts.push(AS_ERROR_SOURCE.to_owned());

    if forms.mutation {
        parts.push(is_retryable_source(throws_errors));
    }

    if forms.query {
        parts.push(USE_FETCH_QUERY_SOURCE.to_owned());
    }

    if forms.mutation {
        parts.push(use_fetch_mutation_source());
    }

    parts.push(format!(
        r"/** The members of `create{api}Queries` and a composable per operation; bind the result to a PascalCase name (`{api}`). */
export function create{api}Composables(client: Client, settings: {api}QueriesSettings = {{}}) {{
const queries = create{api}Queries(client, settings);

return {{
...queries,
{}
}};
}}",
        composables.join("\n\n")
    ));
    parts.push(format!(
        "/** What `create{api}Composables` returns. */\nexport type {api}Composables = ReturnType<typeof create{api}Composables>;"
    ));

    parts.join("\n\n")
}
