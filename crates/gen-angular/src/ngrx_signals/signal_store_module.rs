//! The `ngrx-signals.ts` of one api for `state: ngrx-signals`: per operation a Signal Store
//! feature `with<Op>()` that the app composes into its own `signalStore`. It adds the state slice
//! `<op>` (the status, request, data and typed error of the operation's latest call) and the
//! method `send<Op>(request, call?)`, which sends through the `<Api>Api` service and resolves to
//! the slice its call settled. Reads follow the latest per request key as `state: ngrx` does, and
//! skip the server unless the feature is given a `transferId`, which reads there and hands the
//! data to the browser; writes run side by side, each with its own idempotency key unless the call
//! gives one. The store, and any state beyond the slices, stay the app's. The module's own
//! top-level names never start with `with`, so no feature takes one.

use std::collections::HashSet;

use seampact_family_front_queries::{AS_ERROR_SOURCE, operation_type};
use seampact_family_typescript::{ImportClause, import_statement, jsdoc_text, string_literal};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::refusal_code::NAMES_COLLISION;
use seampact_target::{Refusal, TargetFailure};

use crate::ngrx::call_flows::{
    ACTION_KEY_RUNTIME_IMPORT, LATEST_READ_RXJS_NAMES, LATEST_READ_SOURCE, OUTCOME_SOURCE,
    StateImports, WriteSendNames, action_key_of, action_key_source, call_options_type,
    call_parameter_source, pascal_identifier_of, read_key_expression, write_send_source,
};

/// The module name of the Signal Store file.
pub const NGRX_SIGNALS_MODULE: &str = "ngrx-signals";

const FEATURE_PREFIX: &str = "with";
const METHOD_PREFIX: &str = "send";

const SLICE_TYPES: &str = include_str!("../slice_types.ts.in");

// The NgRx Signals names the module imports, aliased so that no feature takes their name.
const NGRX_SIGNALS_IMPORT: &str = r#"import { patchState, signalStoreFeature, withMethods as ngrxWithMethods, withState as ngrxWithState } from "@ngrx/signals";"#;

const READ_SENDER_SOURCE: &str = include_str!("../read_sender.ts.in");

const WRITE_SENDER_SOURCE: &str = include_str!("../write_sender.ts.in");

/// The state member and the method one operation's feature adds to the app's store.
fn store_members_of(operation: &QueryOperation) -> Result<Vec<String>, TargetFailure> {
    Ok(vec![operation.names.base.clone(), method_name(operation)?])
}

/// A refusal per operation whose feature would add a store member another operation's feature
/// already adds.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when an operation has no identifier.
pub fn refuse_store_member_collisions(plan: &QueryPlan) -> Result<Vec<Refusal>, TargetFailure> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut refusals: Vec<Refusal> = Vec::new();

    for operation in &plan.operations {
        let members = store_members_of(operation)?;
        let taken: Vec<&str> = members
            .iter()
            .filter(|name| seen.contains(*name))
            .map(String::as_str)
            .collect();
        let collision_message = format!(
            "The operation '{}' would add the store member '{}', which another operation's feature already adds.",
            operation.operation_id,
            taken.join("', '")
        );
        let collided = !taken.is_empty();

        seen.extend(members);

        if !collided {
            continue;
        }

        refusals.push(
            Refusal::new(
                NAMES_COLLISION,
                collision_message,
                "Rename the operation in the contract, or drop 'state'.",
            )
            .with_member("")
            .with_operation(Some(operation.operation_id.clone())),
        );
    }

    Ok(refusals)
}

/// The source of `ngrx-signals.ts`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when an operation has no identifier.
pub fn signal_store_module_source(
    plan: &QueryPlan,
    imports: &StateImports,
) -> Result<String, TargetFailure> {
    let api = &plan.api_name;
    let reads = plan
        .operations
        .iter()
        .any(|operation| operation.form == QueryForm::Query);
    let writes = plan
        .operations
        .iter()
        .any(|operation| operation.form == QueryForm::Mutation);
    let keyed_writes = plan
        .operations
        .iter()
        .any(|operation| action_key_of(operation).is_some());
    let mut angular_names: Vec<&str> = vec!["DestroyRef", "inject"];

    if reads {
        angular_names.extend(["makeStateKey", "PLATFORM_ID", "TransferState"]);
    }

    let mut runtime_names: Vec<&str> = Vec::new();

    if reads {
        runtime_names.push("keyRequest");
    }

    if keyed_writes {
        runtime_names.push(ACTION_KEY_RUNTIME_IMPORT);
    }

    let features = plan
        .operations
        .iter()
        .map(|operation| feature_source(operation, api))
        .collect::<Result<Vec<String>, TargetFailure>>()?;
    let mut import_lines: Vec<String> = Vec::new();

    if reads {
        import_lines.push(r#"import { isPlatformServer } from "@angular/common";"#.to_owned());
    }

    import_lines.push(format!(
        "import {{ {} }} from \"@angular/core\";",
        angular_names.join(", ")
    ));
    import_lines.push(NGRX_SIGNALS_IMPORT.to_owned());

    if reads {
        import_lines.push(format!(
            "import {{ {} }} from \"rxjs\";",
            LATEST_READ_RXJS_NAMES.join(", ")
        ));
    }

    import_lines.push(import_statement(
        ImportClause::TypeNamed(&format!("{api}Operations")),
        &imports.queries,
    ));

    if !runtime_names.is_empty() {
        import_lines.push(import_statement(
            ImportClause::Named(&runtime_names.join(", ")),
            &imports.runtime,
        ));
    }

    import_lines.push(import_statement(
        ImportClause::Named(&format!("{api}Api")),
        &imports.service,
    ));

    let mut parts = vec![
        import_lines.join("\n"),
        SLICE_TYPES.to_owned(),
        AS_ERROR_SOURCE.to_owned(),
    ];

    if reads {
        parts.extend([
            OUTCOME_SOURCE.to_owned(),
            LATEST_READ_SOURCE.to_owned(),
            READ_SENDER_SOURCE.to_owned(),
        ]);
    }

    if writes {
        parts.push(WRITE_SENDER_SOURCE.to_owned());
    }

    if keyed_writes {
        parts.push(action_key_source());
    }

    parts.extend(features);

    Ok(parts.join("\n\n"))
}

fn pascal_name(operation: &QueryOperation) -> Result<String, TargetFailure> {
    pascal_identifier_of(&operation.names.base)
}

fn method_name(operation: &QueryOperation) -> Result<String, TargetFailure> {
    Ok(format!("{METHOD_PREFIX}{}", pascal_name(operation)?))
}

fn feature_source(operation: &QueryOperation, api: &str) -> Result<String, TargetFailure> {
    let base = &operation.names.base;
    let types = operation_type(operation, api);
    let slice_type = format!("SliceOf<{types}>");
    let call_type = call_options_type(operation, api);
    let call_parameter = call_parameter_source(operation, &call_type);
    let is_read = operation.form == QueryForm::Query;
    let options_parameter = if is_read {
        "options: ReadFeatureOptions = {}"
    } else {
        ""
    };
    let sender = if is_read {
        read_sender_call(operation, &types)
    } else {
        write_sender_call(operation, api, &types)
    };
    let what = if is_read {
        "reads the latest per request, nothing on the server unless given a `transferId`".to_owned()
    } else {
        let own_key = if action_key_of(operation).is_none() {
            ""
        } else {
            ", each with its own idempotency key unless `call` gives one"
        };

        format!("writes side by side{own_key}")
    };
    let method = method_name(operation)?;

    Ok(format!(
        "/**\n * The feature of {}, to compose into the app's `signalStore`: the state slice `{base}`\n * and `{method}`, which {what}.\n * It resolves to the slice its call settled.\n */\nexport function {FEATURE_PREFIX}{}({options_parameter}) {{\nreturn signalStoreFeature(\nngrxWithState<{{ {base}: {slice_type} }}>({{ {base}: IDLE_SLICE }}),\nngrxWithMethods((store, api = inject({api}Api)) => {{\nconst send = {sender};\n\nreturn {{\n{method}: (request: {types}[\"request\"], {call_parameter}): Promise<{slice_type}> => send(request, call),\n}};\n}}),\n);\n}}",
        jsdoc_text(&string_literal(operation.operation_id.as_str())),
        pascal_name(operation)?
    ))
}

fn call_argument_type(operation: &QueryOperation, call_type: &str) -> String {
    if operation.needs_timeout {
        call_type.to_owned()
    } else {
        format!("{call_type} | undefined")
    }
}

fn slice_writer(operation: &QueryOperation) -> String {
    format!(
        "(slice) => {{\npatchState(store, {{ {}: slice }});\n}}",
        operation.names.base
    )
}

fn read_sender_call(operation: &QueryOperation, types: &str) -> String {
    format!(
        "readSender<{types}[\"request\"], {}, {types}[\"data\"]>(\n(request) => {},\n(request, call, signal) => api.queries.{}(request, call).fetcher(signal),\n{},\noptions,\n)",
        call_argument_type(operation, &format!("{types}[\"call\"]")),
        read_key_expression(operation, "request"),
        operation.names.options,
        slice_writer(operation)
    )
}

fn write_sender_call(operation: &QueryOperation, api: &str, types: &str) -> String {
    let send = write_send_source(
        operation,
        api,
        WriteSendNames {
            parameters: "request, callOptions, attempt",
            request: "request",
            call: "callOptions",
            attempt: "attempt",
        },
    );

    format!(
        "writeSender<{types}[\"request\"], {}, {types}[\"data\"]>(\n{send},\n{},\n)",
        call_argument_type(operation, &call_options_type(operation, api)),
        slice_writer(operation)
    )
}
