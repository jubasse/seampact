//! The handler and hook types of a Node server boundary, on the reference contract.

use seampact_family_node_server::{
    ModuleImports, TypeImports, denial_types, handler_access_type, handler_interface_name,
    import_line, principal_type, requirement_names, unauthenticated_codes,
};
use seampact_family_typescript::operation_identifier;
use seampact_ir::{ContractIr, Operation};
use seampact_target::{ImportSpecifierStyle, Link, TypesDescriptor};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::json;

const FROM_FILE: &str = "boundary/routes.ts";

fn ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |_| Ok(()))
}

fn operation<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<&'ir Operation> {
    ir.operations
        .iter()
        .find(|operation| operation.id.as_str() == id)
        .ok_or_else(|| format!("no operation {id}").into())
}

fn link(kind: &str, location: &serde_json::Value) -> TestResult<Link> {
    Ok(serde_json::from_value(json!({
        "descriptor": { "kind": kind, "style": "typescript", "schemas": {}, "operations": {} },
        "location": location,
    }))?)
}

fn types_descriptor() -> TestResult<TypesDescriptor> {
    let reference = |module: &str, export: &str| json!({ "module": module, "export": export });

    Ok(serde_json::from_value(json!({
        "style": "typescript",
        "schemas": { "UserPrincipal": { "output": reference("schemas", "UserPrincipal") } },
        "operations": {
            "archiveTask": {
                "input": reference("requests", "ArchiveTaskInput"),
                "output": reference("answers", "ArchiveTaskOutput"),
                "errors": reference("errors", "ArchiveTaskErrors"),
            }
        },
    }))?)
}

fn relative_link() -> TestResult<Link> {
    link("types", &json!({ "kind": "relative", "path": "types" }))
}

#[test]
fn names_an_operation_and_the_interface_of_its_resource() -> TestResult {
    let ir = ir()?;

    assert_eq!(operation_identifier(operation(&ir, "getTask")?)?, "getTask");
    assert_eq!(
        handler_interface_name(&ir, operation(&ir, "getTask")?)?,
        "TasksEndpoints"
    );
    assert_eq!(
        handler_interface_name(&ir, operation(&ir, "health")?)?,
        "AppEndpoints"
    );

    Ok(())
}

#[test]
fn imports_only_the_names_the_body_uses_as_whole_words() {
    let body = "const a: Alpha_1 = Beta; let c = Gamma.x; $Delta";

    assert_eq!(
        import_line(
            &["Alpha", "Beta", "Gamma", "Delta", "Alpha_1"],
            "@acme/runtime",
            body
        ),
        r#"import type { Beta, Gamma, Delta, Alpha_1 } from "@acme/runtime";"#
    );
    assert_eq!(
        import_line(&["Missing"], "x", body),
        r#"import type {  } from "x";"#
    );
}

#[test]
fn numbers_each_alias_on_its_first_use_and_prints_one_import_per_module() -> TestResult {
    let link = relative_link()?;
    let mut imports = TypeImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js);
    let schemas = seampact_target::ExportRef {
        module: "schemas".to_owned(),
        export: "Task".to_owned(),
    };
    let errors = seampact_target::ExportRef {
        module: "errors".to_owned(),
        export: "E".to_owned(),
    };

    assert_eq!(imports.reference(&schemas), "types0.Task");
    assert_eq!(imports.reference(&errors), "types1.E");
    assert_eq!(imports.reference(&schemas), "types0.Task");
    assert_eq!(
        imports.lines(),
        [
            r#"import type * as types0 from "../types/schemas.js";"#,
            r#"import type * as types1 from "../types/errors.js";"#,
        ]
    );

    let validators = link_of_module()?;
    let mut value_imports =
        ModuleImports::new(&validators, FROM_FILE, ImportSpecifierStyle::Extensionless);

    assert_eq!(
        value_imports.expression("schemas", "TaskSchema").text,
        "validators0.TaskSchema"
    );
    assert_eq!(
        value_imports.lines(),
        [r#"import * as validators0 from "@acme/validators/schemas.js";"#]
    );

    Ok(())
}

fn link_of_module() -> TestResult<Link> {
    link(
        "validators",
        &json!({ "kind": "module", "specifier": "@acme/validators" }),
    )
}

#[test]
fn the_unauthenticated_codes_of_an_identity_are_listed_once() -> TestResult {
    let ir = ir()?;

    assert_eq!(unauthenticated_codes(&ir, "user"), ["api.unauthenticated"]);
    assert_eq!(
        unauthenticated_codes(&ir, "nobody"),
        [] as [std::string::String; 0]
    );

    Ok(())
}

#[test]
fn types_the_principal_from_the_types_link_and_refuses_one_the_link_lacks() -> TestResult {
    let ir = ir()?;
    let descriptor = types_descriptor()?;
    let link = relative_link()?;
    let mut imports = TypeImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js);
    let mut refusals = Vec::new();

    assert_eq!(
        principal_type(&ir, "user", &descriptor, &mut imports, &mut refusals),
        "types0.UserPrincipal"
    );
    assert_eq!(
        principal_type(&ir, "nobody", &descriptor, &mut imports, &mut refusals),
        "unknown"
    );
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);

    let without_principal: TypesDescriptor =
        serde_json::from_value(json!({ "style": "typescript", "schemas": {}, "operations": {} }))?;

    assert_eq!(
        principal_type(&ir, "user", &without_principal, &mut imports, &mut refusals),
        "unknown"
    );
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "link.types.schema.missing");
    assert_eq!(refusals[0].member.as_deref(), Some("/identities/user"));
    assert!(
        refusals[0]
            .message
            .starts_with("The types link has no output type for the principal 'UserPrincipal'")
    );

    Ok(())
}

#[test]
fn types_what_the_handler_receives_of_its_access() -> TestResult {
    let ir = ir()?;
    let descriptor = types_descriptor()?;
    let link = relative_link()?;
    let mut imports = TypeImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js);

    assert_eq!(
        handler_access_type(&ir, operation(&ir, "getTask")?, &descriptor, &mut imports),
        r#"{ readonly principal: types0.UserPrincipal; readonly scopes: { readonly "channel": ResolvedScope } }"#
    );
    assert_eq!(
        handler_access_type(&ir, operation(&ir, "health")?, &descriptor, &mut imports),
        "Record<never, never>"
    );

    Ok(())
}

#[test]
fn lists_each_right_and_rule_once_in_the_order_first_asked() -> TestResult {
    let ir = ir()?;

    let names = requirement_names(&ir);
    let listed: Vec<&str> = names.iter().map(|entry| entry.name.as_str()).collect();

    assert_eq!(
        listed,
        [
            "tasks.seeEffort",
            "roles",
            "throttle",
            "recentAuth",
            "tasks.read",
            "preferences.digest",
            "tasks.update"
        ]
    );
    let roles = names
        .iter()
        .find(|entry| entry.name == "roles")
        .ok_or("no roles")?;

    assert_eq!(roles.codes, ["api.forbidden"]);
    assert_eq!(
        roles.params.as_ref().map(|params| params.schema.as_str()),
        Some("RolesParams")
    );
    assert_eq!(
        roles
            .params
            .as_ref()
            .map(|params| params.location.member.as_str()),
        Some("/rights/roles/params")
    );
    assert!(
        roles
            .operations
            .iter()
            .all(|operation| operation.requires.len() + operation.field_rights.len() > 0)
    );

    Ok(())
}

#[test]
fn types_a_denial_code_as_an_operations_errors_type_declares_it() -> TestResult {
    let ir = ir()?;
    let descriptor = types_descriptor()?;
    let link = relative_link()?;
    let mut imports = TypeImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js);
    let mut denial = denial_types(&ir, &descriptor, &mut imports);

    assert_eq!(denial(&[]), "never");
    assert_eq!(
        denial(&[
            "api.unauthenticated".to_owned(),
            "made.up".to_owned(),
            "api.forbidden".to_owned()
        ]),
        r#"Omit<Extract<types0.ArchiveTaskErrors, { code: "api.unauthenticated" }>, "status"> | { readonly code: "made.up"; readonly params?: unknown } | { readonly code: "api.forbidden"; readonly params?: unknown }"#
    );

    Ok(())
}
