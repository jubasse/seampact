//! The handler map declarations, the handlers module and the hook types module, on the reference
//! contract.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
mod support;

use seampact_family_node_server::{
    HandlerParameters, NodeServerOptions, handler_map_declarations, handlers_source,
    hook_types_source,
};
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode, ResponsesMode};
use seampact_target::{ImportSpecifierStyle, Link, Refusal};
use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
use serde_json::{Value, json};
use support::{tasks_ir, types_descriptor_json, types_link};

const HANDLERS_FILE: &str = "boundary/handlers.ts";
const HOOKS_FILE: &str = "boundary/hooks.ts";

fn node_options() -> NodeServerOptions {
    NodeServerOptions {
        responses: ResponsesMode::Strict,
        body_validation: true,
        framework_etag: FrameworkEtagMode::Strip,
        catch_all: true,
        compression: CompressionOption::Off,
        rules: None,
    }
}

fn codes(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

fn types_link_without(
    ir: &seampact_ir::ContractIr,
    edit: impl FnOnce(&mut Value),
) -> TestResult<Link> {
    let mut descriptor = types_descriptor_json(ir);

    edit(&mut descriptor);

    Ok(serde_json::from_value(json!({
        "descriptor": descriptor,
        "location": { "kind": "relative", "path": "types" },
    }))?)
}

#[test]
fn the_handler_map_binds_each_operation_to_its_interface_and_method() -> TestResult {
    let ir = tasks_ir()?;
    let mut refusals = Vec::new();
    let lines = handler_map_declarations(
        &ir,
        &node_options(),
        "hono/hono.ts",
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert_eq!(
        lines[0],
        r#"import type { HandlerBindings, ResponseSettings } from "@seampact/server-runtime";"#
    );
    assert_eq!(
        lines[1],
        r#"import type * as Handlers from "../handlers.js";"#
    );
    assert!(lines.contains(&"  readonly TasksEndpoints: Handlers.TasksEndpoints;".to_owned()));
    assert!(lines.contains(
        &r#"  "updateTask": { handlers: "TasksEndpoints", method: "updateTask" },"#.to_owned()
    ));
    assert!(lines
        .iter()
        .any(|line| line.starts_with(r#"type OperationName = "archiveTask" | "assignTask" | "#)));
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            r#"const GENERATED_SETTINGS: ResponseSettings = {"responses":"strict","bodyValidation":true};"#
        )
    );
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn an_api_without_operations_has_no_operation_names() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        *json_at_mut(document, "/operations")? = json!([]);

        Ok(())
    })?;
    let mut refusals = Vec::new();
    let lines = handler_map_declarations(
        &ir,
        &node_options(),
        "express/express.ts",
        &mut refusals,
        ImportSpecifierStyle::Extensionless,
    )?;

    assert!(lines.contains(&"type OperationName = never;".to_owned()));
    assert!(lines.contains(&r#"import type * as Handlers from "../handlers";"#.to_owned()));
    assert!(lines.contains(&"interface ContractHandlers {".to_owned()));

    Ok(())
}

#[test]
fn the_handlers_module_has_one_interface_per_resource_over_the_operations_access() -> TestResult {
    let ir = tasks_ir()?;
    let types = types_link(&ir)?;
    let mut refusals = Vec::new();
    let text = handlers_source(
        &ir,
        &types,
        HANDLERS_FILE,
        HandlerParameters::InputOnly,
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert!(
        text.starts_with(r#"import type { Awaitable, ResolvedScope } from "@seampact/hooks";"#)
    );
    assert!(text.contains(r#"  readonly "health": Record<never, never>;"#));
    assert!(text.contains("  updateTask(input: HandlerInputs[\"updateTask\"]): Awaitable<types"));
    assert!(text.contains("export interface TasksEndpoints {"));
    assert!(text.ends_with("}\n"));
    assert_eq!(refusals, []);

    let decorated = handlers_source(
        &ir,
        &types,
        HANDLERS_FILE,
        HandlerParameters::InputThenDecorated,
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert!(decorated.contains("HandlerInputs[\"health\"], ...decorated: unknown[]): Awaitable<"));

    Ok(())
}

#[test]
fn an_operation_the_types_link_lacks_is_refused_and_left_out_of_the_handlers() -> TestResult {
    let ir = tasks_ir()?;
    let types = types_link_without(&ir, |descriptor| {
        if let Some(operations) = descriptor["operations"].as_object_mut() {
            operations.remove("health");
        }
    })?;
    let mut refusals = Vec::new();
    let text = handlers_source(
        &ir,
        &types,
        HANDLERS_FILE,
        HandlerParameters::InputOnly,
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert_eq!(codes(&refusals), ["link.types.operation.missing"]);
    assert!(!text.contains("health("));
    assert!(!text.contains("AppEndpoints"));

    Ok(())
}

#[test]
fn the_hook_types_name_each_identity_decider_and_scope_the_api_uses() -> TestResult {
    let ir = tasks_ir()?;
    let types = types_link(&ir)?;
    let mut refusals = Vec::new();
    let text = hook_types_source(
        &ir,
        &types,
        HOOKS_FILE,
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert!(text.starts_with(
        "import type { AuthenticateHook, AuthenticateRequest, DecideHook, IdempotencyStore, RequirementRequest, ResolvedScope, ResolveScopeHook, ResolveScopeRequest } from \"@seampact/hooks\";\nimport type { DeciderRegistration, UnexpectedErrorHook } from \"@seampact/server-runtime\";"
    ));
    assert!(text.contains("  readonly \"user\": AuthenticateHook<AuthenticateRequest<{ readonly \"bearer\"?: string; readonly \"sessionCookie\"?: string }>, types"));
    assert!(text.contains("  readonly \"roles\": RequirementRequest<"));
    assert!(
        text.contains("  readonly \"channel\": ResolveScopeHook<ResolveScopeRequest<unknown, ")
    );
    assert!(text.contains("  readonly authenticate: AuthenticateHooks;\n  readonly deciders: readonly DeciderEntry[];\n  readonly scopeResolvers: ScopeResolvers;\n"));
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn a_params_schema_the_types_link_lacks_is_typed_unknown_and_refused() -> TestResult {
    let ir = tasks_ir()?;
    let types = types_link_without(&ir, |descriptor| {
        if let Some(schemas) = descriptor["schemas"].as_object_mut() {
            schemas.remove("RolesParams");
        }
    })?;
    let mut refusals = Vec::new();
    let text = hook_types_source(
        &ir,
        &types,
        HOOKS_FILE,
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert!(text.contains("  readonly \"roles\": RequirementRequest<"));
    assert!(text.contains(", unknown, types"));
    assert!(codes(&refusals).contains(&"link.types.schema.missing"));

    Ok(())
}

#[test]
fn an_api_where_every_operation_is_public_asks_for_no_hooks() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let health = json_at_mut(document, "/operations")?
            .as_array()
            .and_then(|operations| {
                operations
                    .iter()
                    .find(|operation| operation["id"] == "health")
            })
            .cloned()
            .ok_or("no health")?;

        *json_at_mut(document, "/operations")? = json!([health]);

        Ok(())
    })?;
    let types = types_link(&ir)?;
    let mut refusals = Vec::new();
    let text = hook_types_source(
        &ir,
        &types,
        HOOKS_FILE,
        &mut refusals,
        ImportSpecifierStyle::Js,
    )?;

    assert!(text.contains(
        "  readonly authenticate?: AuthenticateHooks;\n  readonly deciders?: readonly DeciderEntry[];\n  readonly scopeResolvers?: ScopeResolvers;\n  readonly idempotencyStore?: IdempotencyStore;\n"
    ));
    assert!(text.contains("export type AuthenticateHooks = {\n\n};"));

    Ok(())
}
