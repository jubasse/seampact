//! The handler map declarations, the handlers module and the hook types module, on the reference
//! contract.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
use crate::handler_map_module::handler_map_declarations;
use crate::handlers_source::{HandlerParameters, handlers_source};
use crate::hook_types_source::hook_types_source;
use crate::options::NodeServerOptions;
use crate::test_support::{tasks_ir, types_descriptor_json, types_link};
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode, ResponsesMode};
use seampact_target::{ImportSpecifierStyle, Link, Refusal};
use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
use serde_json::{Value, json};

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
