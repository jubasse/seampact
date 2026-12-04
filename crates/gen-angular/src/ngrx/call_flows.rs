//! The call flows `state: ngrx` and `state: ngrx-signals` share: one call as an observable of its
//! success or failure, the latest read per request key, the request key of a read, and a write
//! that sends the idempotency key its caller gives.

use seampact_family_fetch_client::texts;
use seampact_family_front_queries::operation_type;
use seampact_family_typescript::{internal_naming_error, string_literal, type_script_identifier};
use seampact_json::stringify_json;
use seampact_naming::{Role, derive_name, split_name};
use seampact_plan::queries::{QueryForm, QueryOperation};
use seampact_target::TargetFailure;

/// The success or failure of one call; an error never leaves the stream.
pub const OUTCOME_SOURCE: &str = include_str!("../outcome.ts.in");

/// Per request key, the latest read wins.
pub const LATEST_READ_SOURCE: &str = include_str!("../latest_read.ts.in");

/// The rxjs names `LATEST_READ_SOURCE` and `OUTCOME_SOURCE` need.
pub const LATEST_READ_RXJS_NAMES: [&str; 10] = [
    "defer",
    "filter",
    "finalize",
    "groupBy",
    "mergeMap",
    "NEVER",
    "Observable",
    "type OperatorFunction",
    "Subject",
    "take",
];

/// The name the action key helper is declared under; no operation's generated name can take it.
const ACTION_KEY_HELPER: &str = "requestWithActionKey";

/// The runtime import the action key helper needs, aliased so that no generated `with<Op>` takes
/// its name.
pub const ACTION_KEY_RUNTIME_IMPORT: &str = "withIdempotencyKey as runtimeWithIdempotencyKey";

/// The name role the generated pascal-case names derive under.
pub const NAME_ROLE: Role = Role::Schema;

const ACTION_KEY_TYPE: &str = "{ readonly idempotencyKey?: string }";

/// The specifiers the state modules import the service, the queries module and the runtime from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateImports {
    /// The service module.
    pub service: String,
    /// The queries module.
    pub queries: String,
    /// The front runtime.
    pub runtime: String,
}

/// The request with the idempotency key a write action gives; without one, the service draws a
/// key per action.
#[must_use]
pub fn action_key_source() -> String {
    format!(
        "// The request with the idempotency key a write action gives; without one, the service draws a key per action.\nfunction {ACTION_KEY_HELPER}<Request extends object | undefined>(\nrequest: Request,\nheaderKey: string,\nidempotencyKey: string | undefined,\n): Request {{\nif (idempotencyKey === undefined) return request;\n\nreturn runtimeWithIdempotencyKey(request, headerKey, () => idempotencyKey);\n}}"
    )
}

/// The parameters of a write's send, and the expressions it reads its request, call options and
/// attempt from.
#[derive(Debug, Clone, Copy)]
pub struct WriteSendNames<'names> {
    /// The parameters of the send.
    pub parameters: &'names str,
    /// The expression of the request.
    pub request: &'names str,
    /// The expression of the call options.
    pub call: &'names str,
    /// The expression of the attempt.
    pub attempt: &'names str,
}

/// The header whose key a write action may give, when the operation has an idempotency header.
#[must_use]
pub fn action_key_of(operation: &QueryOperation) -> Option<&str> {
    if operation.form == QueryForm::Mutation {
        operation.idempotency_header_key.as_deref()
    } else {
        None
    }
}

/// The call options type of an operation, with the action key when it has one.
#[must_use]
pub fn call_options_type(operation: &QueryOperation, api: &str) -> String {
    let action_key = if action_key_of(operation).is_none() {
        String::new()
    } else {
        format!(" & {ACTION_KEY_TYPE}")
    };

    format!("{}[\"call\"]{action_key}", operation_type(operation, api))
}

/// The `call` parameter of an action or a method, required when the client requires a timeout.
#[must_use]
pub fn call_parameter_source(operation: &QueryOperation, call_type: &str) -> String {
    if operation.needs_timeout {
        format!("call: {call_type}")
    } else {
        format!("call?: {call_type}")
    }
}

/// The key a read is grouped by: its request, without the headers the client fills.
#[must_use]
pub fn read_key_expression(operation: &QueryOperation, request: &str) -> String {
    format!(
        "JSON.stringify(keyRequest({request}, {})) ?? \"\"",
        stringify_json(&texts(&operation.filled_header_keys))
    )
}

/// A write's send, a function of `names.parameters`, through the service's mutation fetcher with
/// the attempt, so each attempt sends one idempotency key, or the key its call options give.
#[must_use]
pub fn write_send_source(
    operation: &QueryOperation,
    api: &str,
    names: WriteSendNames<'_>,
) -> String {
    let options = &operation.names.options;
    let call_fallback = if operation.needs_timeout {
        ""
    } else {
        " ?? {}"
    };
    let WriteSendNames {
        parameters,
        request,
        call,
        attempt,
    } = names;

    let Some(header_key) = action_key_of(operation) else {
        return format!(
            "({parameters}) => api.queries.{options}({call}).fetcher({request}, {attempt})"
        );
    };

    format!(
        "({parameters}) => {{\nconst {{ idempotencyKey, ...call }}: {} = {call}{call_fallback};\n\nreturn api.queries\n.{options}(call)\n.fetcher({ACTION_KEY_HELPER}({request}, {}, idempotencyKey), {attempt});\n}}",
        call_options_type(operation, api),
        string_literal(header_key)
    )
}

/// The `PascalCase` identifier of `written` under the generated names' role.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `written` has no name or no identifier.
pub fn pascal_identifier_of(written: &str) -> Result<String, TargetFailure> {
    let name = derive_name(&split_name(written), NAME_ROLE, None)
        .map_err(|error| internal_naming_error(&error))?;

    type_script_identifier(&name)
}
