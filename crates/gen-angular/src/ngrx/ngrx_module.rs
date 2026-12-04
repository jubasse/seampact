//! The `ngrx.ts` of one api for `state: ngrx`: per resource an `NgRx` action group, with per
//! operation the action that asks for the call, its success with the data and its failure with
//! the error; per operation a functional effect that sends the call through the `<Api>Api`
//! service and dispatches the outcome; and `provide<Api>Effects()`. A read is aborted by the next
//! read of the same request and ends in its failure; reads of other requests run side by side.
//! Writes all run (`mergeMap`), each with its own idempotency key unless the action gives one.
//! Reducers, selectors and the state shape stay the app's.

use std::collections::HashSet;

use seampact_family_front_queries::{AS_ERROR_SOURCE, operation_type};
use seampact_family_typescript::{
    ImportClause, import_statement, jsdoc_text, property_key, string_literal,
};
use seampact_plan::queries::{QueryForm, QueryOperation, QueryPlan};
use seampact_plan::refusal_code::NAMES_COLLISION;
use seampact_target::{Refusal, TargetFailure};

use super::call_flows::{
    ACTION_KEY_RUNTIME_IMPORT, LATEST_READ_SOURCE, OUTCOME_SOURCE, StateImports, WriteSendNames,
    action_key_of, action_key_source, call_options_type, call_parameter_source,
    pascal_identifier_of, read_key_expression, write_send_source,
};

/// The module name of the `NgRx` file.
pub const NGRX_MODULE: &str = "ngrx";

const ACTIONS_SUFFIX: &str = "Actions";

/// The action group of one resource, or of the api's operations that have none.
struct ActionGroup<'plan> {
    name: String,
    source: String,
    operations: Vec<&'plan QueryOperation>,
}

/// A refusal per action group that would take the name of another, as two resources spelt apart
/// can, and per event name taken twice in one group, as an operation named after another's
/// success or failure.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a resource has no identifier.
pub fn refuse_action_group_collisions(plan: &QueryPlan) -> Result<Vec<Refusal>, TargetFailure> {
    let groups = action_groups_of(plan)?;
    let mut seen: HashSet<&str> = HashSet::new();
    let mut refusals: Vec<Refusal> = groups.iter().flat_map(refuse_event_collisions).collect();

    for group in &groups {
        if seen.insert(group.name.as_str()) {
            continue;
        }

        refusals.push(located_on(
            Refusal::new(
                NAMES_COLLISION,
                format!(
                    "Two action groups of the api would be named '{}', one of them for '{}'.",
                    group.name, group.source
                ),
                "Rename the resource in the contract, or drop 'state'.",
            ),
            group.operations.first().copied(),
        ));
    }

    Ok(refusals)
}

fn refuse_event_collisions(group: &ActionGroup<'_>) -> Vec<Refusal> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut refusals: Vec<Refusal> = Vec::new();

    for operation in &group.operations {
        let event_names = event_names_of(operation);
        let taken: Vec<&str> = event_names
            .iter()
            .filter(|name| seen.contains(*name))
            .map(String::as_str)
            .collect();

        seen.extend(event_names.iter().cloned());

        if taken.is_empty() {
            continue;
        }

        refusals.push(located_on(
            Refusal::new(
                NAMES_COLLISION,
                format!(
                    "The operation '{}' would add the action '{}' to '{}', which another operation of '{}' already has.",
                    operation.operation_id,
                    taken.join("', '"),
                    group.name,
                    group.source
                ),
                "Rename the operation in the contract, or drop 'state'.",
            ),
            Some(operation),
        ));
    }

    refusals
}

fn located_on(refusal: Refusal, operation: Option<&QueryOperation>) -> Refusal {
    refusal
        .with_member("")
        .with_operation(operation.map(|located| located.operation_id.clone()))
}

fn event_names_of(operation: &QueryOperation) -> Vec<String> {
    let base = &operation.names.base;

    vec![
        base.clone(),
        format!("{base}Success"),
        format!("{base}Failure"),
    ]
}

/// The source of `ngrx.ts`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a resource has no identifier.
pub fn ngrx_module_source(
    plan: &QueryPlan,
    imports: &StateImports,
) -> Result<String, TargetFailure> {
    let api = &plan.api_name;
    let groups = action_groups_of(plan)?;
    let writes = plan
        .operations
        .iter()
        .any(|operation| operation.form == QueryForm::Mutation);
    let reads = plan
        .operations
        .iter()
        .any(|operation| operation.form == QueryForm::Query);
    let keyed_writes = plan
        .operations
        .iter()
        .any(|operation| action_key_of(operation).is_some());
    let mut rxjs_names: Vec<&str> = Vec::new();

    if reads {
        rxjs_names.extend(["defer", "filter", "finalize", "groupBy"]);
    }

    if reads || writes {
        rxjs_names.push("mergeMap");
    }

    rxjs_names.extend(["NEVER", "Observable"]);

    if reads {
        rxjs_names.extend(["type OperatorFunction", "Subject", "take"]);
    }

    let mut runtime_names: Vec<&str> = Vec::new();

    if reads {
        runtime_names.push("keyRequest");
    }

    if keyed_writes {
        runtime_names.push(ACTION_KEY_RUNTIME_IMPORT);
    }

    let effects: Vec<String> = groups
        .iter()
        .flat_map(|group| {
            group
                .operations
                .iter()
                .map(|operation| effect_source(operation, &group.name, api))
        })
        .collect();
    let mut import_lines = vec![
        r#"import { type EnvironmentProviders, inject } from "@angular/core";"#.to_owned(),
        r#"import { Actions, createEffect, ofType, provideEffects } from "@ngrx/effects";"#
            .to_owned(),
        r#"import { createActionGroup, props } from "@ngrx/store";"#.to_owned(),
        format!("import {{ {} }} from \"rxjs\";", rxjs_names.join(", ")),
        import_statement(
            ImportClause::TypeNamed(&format!("{api}Operations")),
            &imports.queries,
        ),
    ];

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
        AS_ERROR_SOURCE.to_owned(),
        OUTCOME_SOURCE.to_owned(),
    ];

    if reads {
        parts.push(LATEST_READ_SOURCE.to_owned());
    }

    if keyed_writes {
        parts.push(action_key_source());
    }

    parts.extend(groups.iter().map(|group| action_group_source(group, api)));
    parts.push(format!(
        "/** Per operation, the effect that sends the call its action asks for and dispatches its success or failure. */\nexport const {api}Effects = {{\n{},\n}};",
        effects.join(",\n\n")
    ));
    parts.push(format!(
        "/** The effects of `{api}Effects`, to list in the app's providers beside `provideStore()` and `provide{api}Api()`. */\nexport function provide{api}Effects(): EnvironmentProviders {{\nreturn provideEffects({api}Effects);\n}}"
    ));

    Ok(parts.join("\n\n"))
}

fn action_groups_of(plan: &QueryPlan) -> Result<Vec<ActionGroup<'_>>, TargetFailure> {
    let api = &plan.api_name;
    let mut groups: Vec<ActionGroup<'_>> = Vec::new();

    for resource in &plan.resources {
        groups.push(ActionGroup {
            name: format!("{}{ACTIONS_SUFFIX}", pascal_identifier_of(resource)?),
            source: format!("{api}/{resource}"),
            operations: plan
                .operations
                .iter()
                .filter(|operation| operation.resource.as_ref() == Some(resource))
                .collect(),
        });
    }

    let without_resource: Vec<&QueryOperation> = plan
        .operations
        .iter()
        .filter(|operation| operation.resource.is_none())
        .collect();

    if !without_resource.is_empty() {
        groups.push(ActionGroup {
            name: format!("{api}Api{ACTIONS_SUFFIX}"),
            source: api.clone(),
            operations: without_resource,
        });
    }

    Ok(groups)
}

fn action_group_source(group: &ActionGroup<'_>, api: &str) -> String {
    let events: Vec<String> = group
        .operations
        .iter()
        .map(|operation| {
            let types = operation_type(operation, api);
            let base = &operation.names.base;
            let call_type = call_options_type(operation, api);
            let call = call_parameter_source(operation, &call_type);

            [
                format!(
                    "{}: props<{{ request: {types}[\"request\"]; {call} }}>(),",
                    property_key(base)
                ),
                format!(
                    "{}: props<{{ request: {types}[\"request\"]; data: {types}[\"data\"] }}>(),",
                    property_key(&format!("{base}Success"))
                ),
                format!(
                    "{}: props<{{ request: {types}[\"request\"]; error: {types}[\"error\"] }}>(),",
                    property_key(&format!("{base}Failure"))
                ),
            ]
            .join("\n")
        })
        .collect();
    let source = string_literal(&group.source);
    let documented_source = jsdoc_text(&source);

    format!(
        "/** The actions of {documented_source}: per operation the call to send, its success with the data and its failure with the error. */\nexport const {} = createActionGroup({{\nsource: {source},\nevents: {{\n{}\n}},\n}});",
        group.name,
        events.join("\n")
    )
}

fn effect_source(operation: &QueryOperation, group: &str, api: &str) -> String {
    let base = &operation.names.base;
    let outcomes = format!(
        "(data) => {group}.{base}Success({{ request: action.request, data }}),\n(error) => {group}.{base}Failure({{ request: action.request, error }}),"
    );
    let flow = if operation.form == QueryForm::Query {
        read_flow_source(operation, &outcomes)
    } else {
        write_flow_source(operation, api, &outcomes)
    };

    format!(
        "{}: createEffect(\n(actions = inject(Actions), api = inject({api}Api)) =>\nactions.pipe(\nofType({group}.{base}),\n{flow},\n),\n{{ functional: true }},\n)",
        property_key(base)
    )
}

fn read_flow_source(operation: &QueryOperation, outcomes: &str) -> String {
    format!(
        "latestReadPerRequest(\n(action) => {},\n(action, superseded) =>\noutcomeOf(\n(signal) => api.queries.{}(action.request, action.call).fetcher(signal),\n{outcomes}\nsuperseded,\n),\n)",
        read_key_expression(operation, "action.request"),
        operation.names.options
    )
}

fn write_flow_source(operation: &QueryOperation, api: &str, outcomes: &str) -> String {
    let send = write_send_source(
        operation,
        api,
        WriteSendNames {
            parameters: "",
            request: "action.request",
            call: "action.call",
            attempt: "action",
        },
    );

    format!("mergeMap((action) =>\noutcomeOf(\n{send},\n{outcomes}\n),\n)")
}
