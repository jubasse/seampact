//! The plain fetch modules of react (ADR 0021 "Plain fetch"): the library's queries module and
//! `hooks.ts`, where `create<Api>Hooks` returns the members of `create<Api>Queries` plus, per
//! operation, a hook built on React's `useState` and `useEffect` alone. A query hook reads on
//! mount and when its request changes, and aborts on unmount and on a request change; it has no
//! cache, so a write refreshes nothing and `refetch` reads again. A mutation hook sends one
//! idempotency key per `mutate`, kept across the retries its `retry` option asks for.

use seampact_family_fetch_client::texts;
use seampact_family_front_queries::{
    AS_ERROR_SOURCE, FetchQueriesOptions, MUTATE_OUTCOME_TYPE, QueriesImports, REQUIRED_CALL_TYPE,
    UnitsImports, caller_options_parameter, fetch_queries_module_source, is_retryable_source,
    mutation_caller_options_source, operation_type, plan_forms, retry_check_source,
};
use seampact_family_typescript::{ImportClause, import_statement, property_key, string_literal};
use seampact_json::stringify_json;
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::target_options::FrontErrors;

use crate::options::ReactQueryOptions;

const QUERY_STATE_TYPES: &str = r#"/** What a query hook returns: the last data and error of its request, and `refetch` to read it again. */
export interface QueryState<Data, Failure> {
readonly data: Data | undefined;
readonly error: Failure | undefined;
readonly isLoading: boolean;
readonly refetch: () => void;
}

/** The caller's query hook options; `call` passes the client's call options, its `signal` aborting the read too. */
export interface QueryCallerOptions<Operation extends AnyOperationTypes> {
readonly call?: Operation["call"];
}"#;

const MUTATION_STATE_TYPES_BODY: &str = r"/**
 * What a mutation hook returns: `mutate` sends a request and resolves to its own outcome, never rejecting; the state
 * shows the latest call.
 */
export interface MutationState<Request, Data, Failure> {
readonly mutate: (request: Request) => Promise<MutateOutcome<Data, Failure>>;
readonly isPending: boolean;
readonly error: Failure | undefined;
readonly data: Data | undefined;
}";

// The read of one request: started by the effect, its result kept only while that request is
// still the hook's.
const USE_FETCH_QUERY_SOURCE: &str = r"interface QuerySnapshot<Data> {
readonly requestKey: string | null;
readonly data: Data | undefined;
readonly error: Error | undefined;
readonly isLoading: boolean;
}

// Reads on mount, on a request change and on `refetch`; the effect's cleanup aborts the read on unmount and on a
// request change. The request is compared by its key, so a new object with the same members reads nothing.
function useFetchQuery<Request, Data>(
request: Request | null,
requestKeyOf: (request: Request) => string,
fetcher: (request: Request, signal: AbortSignal) => Promise<Data>,
): QueryState<Data, Error> {
const latest = useRef({ request, fetcher });
const [refetchCount, setRefetchCount] = useState(0);
const [snapshot, setSnapshot] = useState<QuerySnapshot<Data>>({ requestKey: null, data: undefined, error: undefined, isLoading: false });
const requestKey = request === null ? null : requestKeyOf(request);

useEffect(() => {
latest.current = { request, fetcher };
});

useEffect(() => {
const current = latest.current.request;

if (requestKey === null || current === null) return undefined;

const controller = new AbortController();
const settle = (next: (previous: QuerySnapshot<Data>) => QuerySnapshot<Data>) => {
if (!controller.signal.aborted) setSnapshot(next);
};

setSnapshot((previous) => (previous.requestKey === requestKey ? { ...previous, isLoading: true } : { requestKey, data: undefined, error: undefined, isLoading: true }));
latest.current.fetcher(current, controller.signal).then(
(data) => settle(() => ({ requestKey, data, error: undefined, isLoading: false })),
(rejection: unknown) => settle((previous) => ({ requestKey, data: previous.data, error: asError(rejection), isLoading: false })),
);

return () => controller.abort();
}, [requestKey, refetchCount]);

const refetch = useCallback(() => setRefetchCount((count) => count + 1), []);
// Until the effect starts the read of a new request, the hook shows it loading, without the previous request's data.
const current = snapshot.requestKey === requestKey ? snapshot : { requestKey, data: undefined, error: undefined, isLoading: requestKey !== null };

return { data: current.data, error: current.error, isLoading: current.isLoading, refetch };
}";

// One fetcher and one attempt object per `mutate`, read once and passed to each retry, so the
// retries keep one idempotency key even when the hooks are built again in render; only the
// latest `mutate` writes the state, and every call resolves to its own outcome. The retry check
// sits between the two parts.
const USE_FETCH_MUTATION_BEFORE_RETRY_CHECK: &str = r"interface MutationSnapshot<Data> {
readonly data: Data | undefined;
readonly error: Error | undefined;
readonly isPending: boolean;
}

function useFetchMutation<Request, Data>(
hookName: string,
fetcher: (request: Request, attempt: object) => Promise<Data>,
retry: number,
): MutationState<Request, Data, Error> {
";

const USE_FETCH_MUTATION_AFTER_RETRY_CHECK: &str = r"

const latestFetcher = useRef(fetcher);
const latestMutate = useRef(0);
const [snapshot, setSnapshot] = useState<MutationSnapshot<Data>>({ data: undefined, error: undefined, isPending: false });

useEffect(() => {
latestFetcher.current = fetcher;
});

const mutate = useCallback(
async (request: Request): Promise<MutateOutcome<Data, Error>> => {
const mutateNumber = latestMutate.current + 1;
const fetcher = latestFetcher.current;
const attempt = {};
const settle = (next: MutationSnapshot<Data>) => {
if (latestMutate.current === mutateNumber) setSnapshot(next);
};

latestMutate.current = mutateNumber;
setSnapshot({ data: undefined, error: undefined, isPending: true });

for (let retriesLeft = retry; ; retriesLeft -= 1) {
try {
const data = await fetcher(request, attempt);

settle({ data, error: undefined, isPending: false });

return { data, error: undefined };
} catch (rejection) {
const error = asError(rejection);

if (retriesLeft <= 0 || !isRetryable(error)) {
settle({ data: undefined, error, isPending: false });

return { data: undefined, error };
}
}
}
},
[retry],
);

return { mutate, isPending: snapshot.isPending, error: snapshot.error, data: snapshot.data };
}";

const REACT_IMPORT: &str = "import { useCallback, useEffect, useRef, useState } from \"react\";";

/// The source of `queries.ts`.
pub(crate) fn queries_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    imports: &QueriesImports,
) -> String {
    fetch_queries_module_source(
        plan,
        FetchQueriesOptions {
            errors: options.errors,
        },
        imports,
    )
}

fn mutation_state_types() -> String {
    format!(
        "{MUTATE_OUTCOME_TYPE}\n\n{MUTATION_STATE_TYPES_BODY}\n\n{}",
        mutation_caller_options_source("hook")
    )
}

fn use_fetch_mutation_source() -> String {
    format!(
        "{USE_FETCH_MUTATION_BEFORE_RETRY_CHECK}{}{USE_FETCH_MUTATION_AFTER_RETRY_CHECK}",
        retry_check_source("hookName")
    )
}

fn hook_source(operation: &QueryOperation, api: &str) -> String {
    let names = &operation.names;
    let types = operation_type(operation, api);
    let hook = property_key(&names.hook);
    // A required options object is read directly, an optional one through `?.`.
    let read = if operation.needs_timeout {
        "options."
    } else {
        "options?."
    };

    if operation.form == QueryForm::Mutation {
        let parameter =
            caller_options_parameter(operation, &format!("MutationCallerOptions<{types}>"));

        return format!(
            "{hook}: ({parameter}): MutationState<{types}[\"request\"], {types}[\"data\"], {types}[\"error\"]> =>\nuseFetchMutation({}, (request: {types}[\"request\"], attempt: object) => queries.{}({read}call).fetcher(request, attempt), {read}retry ?? 0),",
            string_literal(&names.hook),
            names.options
        );
    }

    let filled = stringify_json(&texts(&operation.filled_header_keys));
    let parameter = caller_options_parameter(operation, &format!("QueryCallerOptions<{types}>"));

    format!(
        "{hook}: (request: {types}[\"request\"] | null, {parameter}): QueryState<{types}[\"data\"], {types}[\"error\"]> =>\nuseFetchQuery(\nrequest,\n(current) => JSON.stringify([keyRequest(current, {filled})]),\n(current, signal) => queries.{}(current, {read}call).fetcher(signal),\n),",
        names.options
    )
}

/// The source of `hooks.ts`; `imports` holds the specifiers of the client, the queries module
/// and the runtime.
pub(crate) fn hooks_module_source(
    plan: &QueryPlan,
    options: &ReactQueryOptions,
    imports: &UnitsImports,
) -> String {
    let api = &plan.api_name;
    let forms = plan_forms(plan);
    let throws_errors = options.errors == FrontErrors::Throw;
    let create_queries = format!("create{api}Queries");
    let operations_type = format!("type {api}Operations");
    let settings_type = format!("type {api}QueriesSettings");
    let mut queries_names: Vec<&str> = vec![&create_queries];

    if throws_errors && forms.mutation {
        queries_names.push("isContractError");
    }

    queries_names.extend(["type AnyOperationTypes", &operations_type, &settings_type]);

    let hooks: Vec<String> = plan
        .operations
        .iter()
        .map(|operation| hook_source(operation, api))
        .collect();
    let mut import_lines = vec![
        REACT_IMPORT.to_owned(),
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

    let mut parts: Vec<String> = options
        .client_directive()
        .map(str::to_owned)
        .into_iter()
        .collect();

    parts.push(import_lines.join("\n"));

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
        r"/** The members of `create{api}Queries` and a hook per operation; bind the result to a PascalCase name (`{api}`). */
export function create{api}Hooks(client: Client, settings: {api}QueriesSettings = {{}}) {{
const queries = create{api}Queries(client, settings);

return {{
...queries,
{}
}};
}}",
        hooks.join("\n\n")
    ));
    parts.push(format!(
        "/** What `create{api}Hooks` returns. */\nexport type {api}Hooks = ReturnType<typeof create{api}Hooks>;"
    ));

    parts.join("\n\n")
}
