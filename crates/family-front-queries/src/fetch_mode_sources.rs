//! The source parts of a plain fetch hooks or composables module every TypeScript front target
//! shares (ADR 0021 "Plain fetch"): the mutation outcome and caller option types, the
//! rejection-to-`Error` helper, the retry rule and the check of the `retry` option, and the
//! mutation function of the frameworks whose state lives in plain reactive cells (Vue refs,
//! Angular signals). React's state stays in its target.

use seampact_family_typescript::string_literal;
use seampact_plan::queries::QueryOperation;
use seampact_plan::target_options::FrontErrors;

const ABORT_ERROR_NAME: &str = "AbortError";

/// The type one `mutate` call resolves to.
pub const MUTATE_OUTCOME_TYPE: &str = "/** What one `mutate` call resolves to: its data, or its error. */\nexport type MutateOutcome<Data, Failure> = { readonly data: Data; readonly error: undefined } | { readonly data: undefined; readonly error: Failure };";

/// The helper that turns any rejection into an `Error`.
pub const AS_ERROR_SOURCE: &str = "// A rejection as an `Error`, the value kept as its cause when it is not one.\nfunction asError(rejection: unknown): Error {\nreturn rejection instanceof Error ? rejection : new Error(String(rejection), { cause: rejection });\n}";

/// How a framework builds and writes the reactive cells a fetch mutation keeps its state in.
#[derive(Debug, Clone, Copy)]
pub struct ReactiveCells {
    /// The function the mutation is named.
    pub function_name: &'static str,
    /// The name of the parameter naming the generated member.
    pub member_name_parameter: &'static str,
    /// The cell constructor, as in `shallowRef` or `signal`.
    pub cell_constructor: &'static str,
    /// The statement writing `value` into the cell `cell`.
    pub write: fn(cell: &str, value: &str) -> String,
}

/// The caller options of a mutation hook or composable; `unit_name` is what the framework calls
/// it (`hook`, `composable`).
#[must_use]
pub fn mutation_caller_options_source(unit_name: &str) -> String {
    format!(
        r#"/** The caller's mutation {unit_name} options: `retry`, a whole count, sends a rejected write again that many times, with the same idempotency key. */
export interface MutationCallerOptions<Operation extends AnyOperationTypes> {{
readonly call?: Operation["call"];
readonly retry?: number;
}}"#
    )
}

/// The rule of which failed write is sent again: a declared error is the server's answer and an
/// abort the caller's choice, so only another rejection is retried.
#[must_use]
pub fn is_retryable_source(errors: FrontErrors) -> String {
    let declared = match errors {
        FrontErrors::Throw => "!isContractError(error) && ",
        FrontErrors::Data => "",
    };

    format!(
        "function isRetryable(error: Error): boolean {{\nreturn {declared}error.name !== {};\n}}",
        string_literal(ABORT_ERROR_NAME)
    )
}

/// The refusal of a `retry` option that is not a whole count; `name_parameter` names the hook or
/// composable.
#[must_use]
pub fn retry_check_source(name_parameter: &str) -> String {
    format!(
        "if (!Number.isInteger(retry) || retry < 0) {{\nthrow new Error(`${{{name_parameter}}}: the option retry is ${{retry}}, not a whole count of retries; pass 0 or more.`);\n}}"
    )
}

/// The options parameter of a hook or composable, required when the client method requires a
/// timeout.
#[must_use]
pub fn caller_options_parameter(operation: &QueryOperation, type_text: &str) -> String {
    if operation.needs_timeout {
        format!("options: WithRequiredCall<{type_text}>")
    } else {
        format!("options?: {type_text}")
    }
}

/// The fetch mutation over reactive cells: one attempt object per `mutate`, passed to each retry,
/// so the retries keep one idempotency key even when the options are rebuilt per attempt; only
/// the latest `mutate` writes the cells, and every call resolves to its own outcome. A write is
/// not aborted when its owner is destroyed.
#[must_use]
pub fn cells_mutation_source(cells: &ReactiveCells) -> String {
    let ReactiveCells {
        function_name,
        member_name_parameter,
        cell_constructor,
        write,
    } = cells;
    let retry_check = retry_check_source(member_name_parameter);
    let write_next_data = write("data", "nextData");
    let write_next_error = write("error", "nextError");
    let write_not_pending = write("isPending", "false");
    let clear_data = write("data", "undefined");
    let clear_error = write("error", "undefined");
    let set_pending = write("isPending", "true");

    format!(
        r"function {function_name}<Request, Data>(
{member_name_parameter}: string,
fetcher: (request: Request, attempt: object) => Promise<Data>,
retry: number,
): MutationState<Request, Data, Error> {{
{retry_check}

const data = {cell_constructor}<Data | undefined>(undefined);
const error = {cell_constructor}<Error | undefined>(undefined);
const isPending = {cell_constructor}(false);
let latestMutate = 0;

const mutate = async (request: Request): Promise<MutateOutcome<Data, Error>> => {{
const mutateNumber = latestMutate + 1;
const attempt = {{}};
const settle = (nextData: Data | undefined, nextError: Error | undefined) => {{
if (latestMutate !== mutateNumber) return;

{write_next_data}
{write_next_error}
{write_not_pending}
}};

latestMutate = mutateNumber;
{clear_data}
{clear_error}
{set_pending}

for (let retriesLeft = retry; ; retriesLeft -= 1) {{
try {{
const answer = await fetcher(request, attempt);

settle(answer, undefined);

return {{ data: answer, error: undefined }};
}} catch (rejection) {{
const failure = asError(rejection);

if (retriesLeft <= 0 || !isRetryable(failure)) {{
settle(undefined, failure);

return {{ data: undefined, error: failure }};
}}
}}
}}
}};

return {{ mutate, isPending, error, data }};
}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_retry_check_names_the_hook_it_belongs_to_in_a_template_literal() {
        assert_eq!(
            retry_check_source("name"),
            "if (!Number.isInteger(retry) || retry < 0) {\nthrow new Error(`${name}: the option retry is ${retry}, not a whole count of retries; pass 0 or more.`);\n}"
        );
    }

    #[test]
    fn only_a_rejection_that_is_neither_a_declared_error_nor_an_abort_is_retried() {
        assert_eq!(
            is_retryable_source(FrontErrors::Throw),
            "function isRetryable(error: Error): boolean {\nreturn !isContractError(error) && error.name !== \"AbortError\";\n}"
        );
        assert_eq!(
            is_retryable_source(FrontErrors::Data),
            "function isRetryable(error: Error): boolean {\nreturn error.name !== \"AbortError\";\n}"
        );
    }
}
