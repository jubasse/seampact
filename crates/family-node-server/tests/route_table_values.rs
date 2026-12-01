//! The params members, template slots, framework-route check and input rules type of a route table.

use seampact_family_node_server::{
    framework_routes_value, input_rules_type_source, names_of, object_param_members,
    params_require_a_member, source_of, template_writes_slot,
};
use seampact_ir::Template;
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteCheck, FrameworkRouteScope, ImportSpecifierStyle,
    LinkStyle, RouteCheckOrigin,
};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::json;

fn template(raw: serde_json::Value) -> TestResult<Template> {
    Ok(serde_json::from_value(raw)?)
}

#[test]
fn a_params_object_requires_the_members_that_are_neither_optional_nor_defaulted() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let members = object_param_members(&ir, Some("RolesParams"));

    assert!(members.is_some());
    assert!(params_require_a_member(
        Some("RolesParams"),
        members.as_deref()
    ));
    assert_eq!(
        names_of(members.as_deref()),
        Some(vec!["allowed".to_owned()])
    );
    assert_eq!(object_param_members(&ir, Some("Undeclared")), None);
    assert_eq!(object_param_members(&ir, None), None);
    assert!(!params_require_a_member(None, None));
    assert!(params_require_a_member(Some("Undeclared"), None));
    assert!(!params_require_a_member(Some("X"), Some(&[])));
    assert_eq!(names_of(Some(&[])), None);

    Ok(())
}

#[test]
fn a_template_writes_a_slot_as_a_slot_in_a_text_an_item_an_each_or_a_member() -> TestResult {
    let slot = |name: &str| json!({ "kind": "slot", "slot": name, "path": [] });
    let text = template(
        json!({ "kind": "text", "parts": [{ "kind": "text", "text": "a" }, slot("page")] }),
    )?;
    let array = template(json!({ "kind": "array", "items": [slot("page")] }))?;
    let each = template(json!({ "kind": "each", "of": "items", "as": slot("page") }))?;
    let object = template(json!({
        "kind": "object",
        "members": [{ "name": { "kind": "slot", "slot": "page" }, "value": { "kind": "literal", "value": 1 } }],
    }))?;

    for node in [&text, &array, &each, &object] {
        assert!(template_writes_slot(node, "page"));
        assert!(!template_writes_slot(node, "other"));
    }

    assert!(!template_writes_slot(
        &template(json!({ "kind": "literal", "value": "page" }))?,
        "page"
    ));
    assert!(!template_writes_slot(
        &template(json!({ "kind": "tuple" }))?,
        "page"
    ));

    Ok(())
}

#[test]
fn writes_the_framework_route_check_with_its_allowances_and_scope() {
    let allowance = FrameworkRouteAllowance {
        method: Some("get".to_owned()),
        path: "/docs".to_owned(),
        reason: "the docs".to_owned(),
    };
    let on = |scope| FrameworkRouteCheck::On {
        allowed: vec![allowance.clone()],
        scope,
        origin: RouteCheckOrigin::Written,
    };
    let base_paths = ["/api/v1".to_owned()];

    assert_eq!(
        source_of(&framework_routes_value(
            &FrameworkRouteCheck::Off,
            &base_paths
        )),
        r#"{ "status": "off" }"#
    );
    assert_eq!(
        source_of(&framework_routes_value(
            &on(FrameworkRouteScope::Strict),
            &base_paths
        )),
        r#"{ "status": "on", "allowed": [{ "method": "GET", "path": "/docs", "reason": "the docs" }], "scope": "strict" }"#
    );
    assert_eq!(
        source_of(&framework_routes_value(
            &FrameworkRouteCheck::DEFAULT,
            &base_paths
        )),
        r#"{ "status": "on", "allowed": [], "scope": { "basePaths": ["/api/v1"] } }"#
    );
}

#[test]
fn types_the_input_rules_of_each_operation_with_input_over_the_handler_inputs() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let source = input_rules_type_source(
        &ir,
        "@seampact/server-runtime",
        LinkStyle::StandardSchema,
        "boundary/routes.ts",
        ImportSpecifierStyle::Js,
        |operation| {
            (operation.id.as_str() == "createTask")
                .then(|| "validators0.createTaskInput".to_owned())
        },
    )?;

    assert_eq!(
        source.imports,
        [
            r#"import type { InputRuleSchema } from "@seampact/server-runtime";"#,
            r#"import type { HandlerInputs } from "../handlers.js";"#,
        ]
    );
    assert!(
        source.declaration[1]
            .starts_with("export type InputRules = {\n  readonly \"createTask\"?: {\n")
    );
    assert!(source.declaration[1].contains(
        r#"    readonly path?: InputRuleSchema<typeof validators0.createTaskInput, HandlerInputs["createTask"]["path"]>;"#
    ));
    assert!(source.declaration[1].contains(r#"readonly body?: InputRuleSchema<typeof validators0.createTaskInput, HandlerInputs["createTask"]["body"]>;"#));
    assert!(source.declaration[1].ends_with("  };\n};"));

    let classes = input_rules_type_source(
        &ir,
        "@seampact/server-runtime",
        LinkStyle::ClassValidator,
        "routes.ts",
        ImportSpecifierStyle::Extensionless,
        |_| None,
    )?;

    assert_eq!(
        classes.imports[0],
        r#"import type { InputRuleClass } from "@seampact/server-runtime";"#
    );
    assert_eq!(
        classes.imports[1],
        r#"import type { HandlerInputs } from "./handlers";"#
    );
    assert_eq!(classes.declaration[1], "export type InputRules = {\n\n};");

    Ok(())
}
