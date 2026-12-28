//! The handler and hook types of a Node server boundary, on the reference contract.

use crate::module_imports::ModuleImports;
use crate::server_types::{import_line, principal_type};
use crate::type_imports::TypeImports;
use seampact_ir::ContractIr;
use seampact_target::{ImportSpecifierStyle, Link, TypesDescriptor};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::json;

const FROM_FILE: &str = "boundary/routes.ts";

fn ir() -> TestResult<ContractIr> {
    reference_ir_with("tasks", |_| Ok(()))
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
