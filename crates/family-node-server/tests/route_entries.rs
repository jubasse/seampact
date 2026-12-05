//! The route table entries of an operation's access, requirements, errors and forms, and the
//! route table module of the reference contract.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
mod support;

use seampact_family_node_server::{
    ModuleImports, RouteTableOptions, ValidatorLink, access_entry, error_entry, error_format,
    handler_forms, requirement_entry, route_entry, route_table_source, signed_source, source_of,
};
use seampact_ir::{Access, ContractIr};
use seampact_js::FiniteNumber;
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode};
use seampact_target::{
    FrameworkRouteCheck, HookBootCheck, ImportSpecifierStyle, IrLocation, Refusal,
};
use seampact_target_testing::{TestResult, json_at_mut, operation_index, reference_ir_with};
use serde_json::{Value, json};
use support::{FROM_FILE, operation, tasks_ir, validators_descriptor, validators_link};

fn location_of(ir: &ContractIr, id: &str) -> TestResult<IrLocation> {
    let (index, operation) = operation(ir, id)?;

    Ok(IrLocation::operation_location(index, operation.id.clone()))
}

fn codes(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

fn table_options() -> RouteTableOptions {
    RouteTableOptions {
        generator_version: "2.0.0".to_owned(),
        with_item_validators: false,
        framework_routes: FrameworkRouteCheck::Off,
        hook_check: HookBootCheck::Error,
        mount: String::new(),
        compression: CompressionOption::Off,
        framework_etag: FrameworkEtagMode::Strip,
        catch_all: true,
        import_specifiers: ImportSpecifierStyle::Js,
    }
}

fn edited(edit: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    reference_ir_with("tasks", edit)
}

fn set_at(document: &mut Value, pointer: &str, value: Value) -> TestResult {
    *json_at_mut(document, pointer)? = value;

    Ok(())
}

// Adds the member `name` to the object at `pointer`.
fn add_member(document: &mut Value, pointer: &str, name: &str, value: Value) -> TestResult {
    json_at_mut(document, pointer)?
        .as_object_mut()
        .ok_or("no object")?
        .insert(name.to_owned(), value);

    Ok(())
}

#[test]
fn names_each_form_the_boundary_leaves_to_the_handler() -> TestResult {
    let ir = tasks_ir()?;
    let forms = |id: &str| -> TestResult<Vec<(String, Option<String>)>> {
        let (_, operation) = operation(&ir, id)?;
        let warnings = handler_forms(&ir, operation, &location_of(&ir, id)?);

        Ok(warnings
            .into_iter()
            .map(|warning| (warning.code, warning.member))
            .collect())
    };

    assert_eq!(
        forms("updateTask")?,
        [(
            "concurrency.handler".to_owned(),
            Some("/operations/16/concurrency".to_owned())
        )]
    );
    assert_eq!(
        forms("deleteDraft")?,
        [(
            "owner.handler".to_owned(),
            Some("/operations/3/owner".to_owned())
        )]
    );
    assert_eq!(
        forms("listTasks")?,
        [(
            "paging.sortKeys.handler".to_owned(),
            Some("/operations/11/paging".to_owned())
        )]
    );
    assert_eq!(forms("health")?, []);

    Ok(())
}

#[test]
fn an_error_entry_carries_its_status_roles_role_params_and_param_names() -> TestResult {
    let ir = tasks_ir()?;
    let (_, operation) = operation(&ir, "updateTask")?;
    let location = location_of(&ir, "updateTask")?;
    let mut refusals = Vec::new();
    let entries: Vec<String> = operation
        .errors
        .iter()
        .enumerate()
        .map(|(index, error)| {
            source_of(&error_entry(
                &ir,
                error,
                &location.below_index("errors", index),
                &mut refusals,
            ))
        })
        .collect();

    assert_eq!(
        entries[1],
        r#"{ "code": "api.unauthenticated", "status": 401, "nature": "refused", "roles": ["unauthenticated"] }"#
    );
    assert_eq!(
        entries[3],
        r#"{ "code": "api.forbidden", "status": 403, "nature": "refused", "roles": ["forbidden"], "roleParams": { "forbidden": { "kind": "object", "members": [{ "name": "pointer", "value": { "kind": "slot", "slot": "pointer", "path": [] } }] } }, "paramNames": ["pointer"] }"#
    );
    assert!(entries[0].contains(r#""requiresParams": true, "requiredParams": ["issues"]"#));
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn an_error_code_the_ir_does_not_declare_is_refused_and_written_null() -> TestResult {
    let ir = tasks_ir()?;
    let (_, operation) = operation(&ir, "getTask")?;
    let mut error = operation.errors[0].clone();

    error.code = serde_json::from_value(json!("api.undeclared"))?;

    let mut refusals = Vec::new();
    let location = location_of(&ir, "getTask")?.below_index("errors", 0);

    assert_eq!(
        source_of(&error_entry(&ir, &error, &location, &mut refusals)),
        "null"
    );
    assert_eq!(codes(&refusals), ["error.unresolved"]);
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/operations/7/errors/0")
    );

    Ok(())
}

#[test]
fn the_error_format_names_the_media_body_code_member_and_params_merge() -> TestResult {
    let ir = tasks_ir()?;
    let mut refusals = Vec::new();
    let format = source_of(&error_format(&ir, &mut refusals));

    assert!(format.starts_with(r#"{ "media": "application/problem+json", "body": { "kind": "object", "members": [{ "name": "type", "value": { "kind": "slot", "slot": "code", "path": [] } }"#));
    assert!(format.ends_with(r#""codeMember": "code", "mergeParams": true }"#));
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn an_api_without_operations_has_the_default_error_format() -> TestResult {
    let ir = edited(|document| set_at(document, "/operations", json!([])))?;
    let mut refusals = Vec::new();

    assert_eq!(
        source_of(&error_format(&ir, &mut refusals)),
        r#"{ "media": "application/json", "body": { "kind": "object", "members": [] }, "codeMember": "code", "mergeParams": false }"#
    );
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn several_formats_error_headers_and_a_codeless_body_are_refused() -> TestResult {
    let several = edited(|document| {
        let bare = json_at_mut(document, "/formats/bare")?.clone();
        let index = operation_index(document, "getTask")?;

        add_member(document, "/formats", "other", bare)?;
        set_at(
            document,
            &format!("/operations/{index}/format"),
            json!("other"),
        )
    })?;
    let mut refusals = Vec::new();

    error_format(&several, &mut refusals);

    assert_eq!(codes(&refusals), ["format.several.unsupported"]);
    assert_eq!(refusals[0].member.as_deref(), Some("/formats/bare"));

    let codeless = edited(|document| {
        set_at(
            document,
            "/formats/bare/error/body",
            json!({ "kind": "object", "members": [] }),
        )?;
        set_at(
            document,
            "/formats/bare/error/headers",
            json!([{ "name": "x-error", "value": { "kind": "literal", "value": "1" } }]),
        )
    })?;
    let mut refusals = Vec::new();
    let format = source_of(&error_format(&codeless, &mut refusals));

    assert_eq!(
        codes(&refusals),
        [
            "format.error.headers.unsupported",
            "format.error.codeless.unsupported"
        ]
    );
    assert!(format.ends_with(r#""codeMember": "code", "mergeParams": false }"#));

    Ok(())
}

#[test]
fn the_access_of_an_operation_is_public_a_credential_identity_or_a_signed_one() -> TestResult {
    let ir = tasks_ir()?;
    let link = validators_link(&ir, "standard-schema")?;
    let descriptor = validators_descriptor(&ir, "standard-schema")?;
    let entry_of = |id: &str| -> TestResult<(String, Vec<String>)> {
        let (_, operation) = operation(&ir, id)?;
        let mut validators = ValidatorLink {
            validators: &descriptor,
            imports: ModuleImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js),
        };
        let mut refusals = Vec::new();
        let entry = access_entry(
            &ir,
            operation,
            &location_of(&ir, id)?,
            &mut validators,
            &mut refusals,
        );

        Ok((
            source_of(&entry),
            refusals.into_iter().map(|refusal| refusal.code).collect(),
        ))
    };

    assert_eq!(entry_of("health")?.0, r#"{ "kind": "public" }"#);
    assert_eq!(
        entry_of("createTask")?.0,
        r#"{ "kind": "identity", "identity": "user", "principalSchema": "UserPrincipal", "principalValidator": validators0.UserPrincipalOutput, "anonymousAllowed": false, "credentials": [{ "scheme": "bearer", "in": "bearer" }, { "scheme": "sessionCookie", "in": "cookie", "name": "__Host-session" }], "csrfHeader": "X-Csrf-Token" }"#
    );
    assert_eq!(
        entry_of("payments")?.0,
        r#"{ "kind": "identity", "identity": "stripe", "anonymousAllowed": false, "credentials": [], "signed": { "scheme": "stripeSignature", "header": "stripe-signature", "format": "t={ts},v1={sig}", "keyId": "stripe", "template": { "algorithm": "hmac-sha256", "payload": "{ts}.{rawBody}", "encoding": "hex", "toleranceMs": 300000 } }, "principalSchema": "WebhookCaller", "principalValidator": validators0.WebhookCallerOutput }"#
    );

    Ok(())
}

#[test]
fn optional_authentication_and_an_undeclared_identity_are_refused() -> TestResult {
    let optional = reference_ir_with("tasksOptionalAuth", |_| Ok(()))?;
    let descriptor = validators_descriptor(&optional, "standard-schema")?;
    let link = validators_link(&optional, "standard-schema")?;
    let mut validators = ValidatorLink {
        validators: &descriptor,
        imports: ModuleImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js),
    };
    let (index, with_optional) = optional
        .operations
        .iter()
        .enumerate()
        .find(|(_, operation)| matches!(operation.access, Access::Optional(_)))
        .ok_or("no optional access")?;
    let mut refusals = Vec::new();
    let entry = access_entry(
        &optional,
        with_optional,
        &IrLocation::operation_location(index, with_optional.id.clone()),
        &mut validators,
        &mut refusals,
    );

    assert_eq!(source_of(&entry), "null");
    assert_eq!(codes(&refusals), ["access.optional.unsupported"]);

    let ir = tasks_ir()?;
    let (_, getter) = operation(&ir, "getTask")?;
    let mut undeclared = getter.clone();

    undeclared.access = serde_json::from_value(
        json!({ "kind": "identity", "identity": "ghost", "schemes": [], "origin": { "layer": "api", "pointer": "/x" } }),
    )?;

    let mut refusals = Vec::new();
    let entry = access_entry(
        &ir,
        &undeclared,
        &location_of(&ir, "getTask")?,
        &mut validators,
        &mut refusals,
    );

    assert_eq!(source_of(&entry), "null");
    assert_eq!(codes(&refusals), ["identity.unresolved"]);

    Ok(())
}

fn signed_refusals(
    edit: impl FnOnce(&mut Value) -> TestResult,
) -> TestResult<(String, Vec<String>)> {
    let ir = edited(edit)?;
    let mut refusals = Vec::new();
    let entry = signed_source(&ir, "stripeSignature", &IrLocation::root(), &mut refusals);

    Ok((
        source_of(&entry),
        refusals.into_iter().map(|refusal| refusal.code).collect(),
    ))
}

#[test]
fn a_signature_the_runtime_cannot_verify_is_refused_and_written_null() -> TestResult {
    let ir = tasks_ir()?;
    let mut refusals = Vec::new();

    assert_eq!(
        source_of(&signed_source(
            &ir,
            "bearer",
            &IrLocation::root(),
            &mut refusals
        )),
        "null"
    );
    assert_eq!(codes(&refusals), ["scheme.unresolved"]);

    let application = signed_refusals(|document| {
        set_at(
            document,
            "/schemes/stripeSignature/signature",
            json!({ "verify": "application", "headers": [] }),
        )
    })?;

    assert_eq!(application.0, "null");
    assert_eq!(application.1, ["signature.application.unsupported"]);

    let read_key = signed_refusals(|document| {
        set_at(
            document,
            "/schemes/stripeSignature/signature/key",
            json!({ "kind": "from", "from": { "in": "header", "name": "x-key" } }),
        )
    })?;

    assert_eq!(read_key.1, ["signature.key.source.unsupported"]);

    let unnamed = signed_refusals(|document| {
        json_at_mut(document, "/schemes/stripeSignature")?
            .as_object_mut()
            .ok_or("no object")?
            .remove("name");

        Ok(())
    })?;

    assert_eq!(unnamed.1, ["scheme.signature.header"]);

    Ok(())
}

#[test]
fn a_right_and_a_rule_requirement_are_written_with_their_errors() -> TestResult {
    let ir = tasks_ir()?;
    let (_, create) = operation(&ir, "createTask")?;
    let location = location_of(&ir, "createTask")?;
    let mut refusals = Vec::new();
    let entries: Vec<String> = create
        .requires
        .iter()
        .enumerate()
        .map(|(index, requirement)| {
            source_of(&requirement_entry(
                &ir,
                requirement,
                &location.below_index("requires", index),
                &mut refusals,
            ))
        })
        .collect();

    assert_eq!(
        entries[0],
        r#"{ "kind": "rule", "name": "throttle", "bucket": { "id": "write", "key": [{ "in": "principal", "name": "userId" }], "limit": 60, "windowMs": 60000 }, "errors": ["api.rate_limited"] }"#
    );
    assert_eq!(
        entries[1],
        r#"{ "kind": "right", "name": "roles", "params": {"allowed":["owner","editor"]}, "subject": { "type": "channel", "source": { "in": "scope", "name": "channel" } }, "errors": ["api.forbidden"] }"#
    );
    assert_eq!(refusals, []);

    Ok(())
}

#[test]
fn requirement_params_are_written_as_json_does_in_its_member_and_number_text() -> TestResult {
    let ir = edited(|document| {
        let index = operation_index(document, "assignTask")?;

        set_at(
            document,
            &format!("/operations/{index}/requires/0/params"),
            json!({ "b": [1, 2.5, "é\n\u{2028}"], "10": null, "9": 1e21 }),
        )
    })?;
    let (_, assign) = operation(&ir, "assignTask")?;
    let mut refusals = Vec::new();
    let entry = source_of(&requirement_entry(
        &ir,
        &assign.requires[0],
        &location_of(&ir, "assignTask")?.below_index("requires", 0),
        &mut refusals,
    ));

    assert!(
        entry.contains(r#""params": {"9":1e+21,"10":null,"b":[1,2.5,"é\n"#),
        "{entry}"
    );

    Ok(())
}

#[test]
fn a_rule_proof_outside_the_body_is_refused() -> TestResult {
    let ir = edited(|document| {
        add_member(
            document,
            "/rules/throttle",
            "proof",
            json!({ "in": "header", "name": "x-proof", "schema": { "kind": "scalar", "type": "string", "refinements": [] } }),
        )
    })?;
    let (_, create) = operation(&ir, "createTask")?;
    let mut refusals = Vec::new();
    let entry = source_of(&requirement_entry(
        &ir,
        &create.requires[0],
        &location_of(&ir, "createTask")?.below_index("requires", 0),
        &mut refusals,
    ));

    assert!(entry.contains(r#""proof": "x-proof""#), "{entry}");
    assert_eq!(codes(&refusals), ["rule.proof.placement.unsupported"]);

    Ok(())
}

#[test]
fn a_route_entry_without_its_input_validator_is_refused_and_has_a_null_validator() -> TestResult {
    let ir = tasks_ir()?;
    let link = validators_link(&ir, "standard-schema")?;
    let mut descriptor = validators_descriptor(&ir, "standard-schema")?;

    descriptor.operations.shift_remove("health");

    let mut validators = ValidatorLink {
        validators: &descriptor,
        imports: ModuleImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js),
    };
    let (_, health) = operation(&ir, "health")?;
    let mut refusals = Vec::new();
    let entry = source_of(&route_entry(
        &ir,
        health,
        &location_of(&ir, "health")?,
        &mut validators,
        &table_options(),
        &mut refusals,
    )?);

    assert!(entry.contains(r#""validator": null"#), "{entry}");
    assert_eq!(codes(&refusals), ["link.validators.operation.missing"]);

    Ok(())
}

#[test]
fn a_table_response_names_the_item_key_and_a_missing_one_is_refused() -> TestResult {
    let ir = tasks_ir()?;
    let link = validators_link(&ir, "standard-schema")?;
    let descriptor = validators_descriptor(&ir, "standard-schema")?;
    let entry_of = |ir: &ContractIr, with_items: bool| -> TestResult<(String, Vec<String>)> {
        let mut validators = ValidatorLink {
            validators: &descriptor,
            imports: ModuleImports::new(&link, FROM_FILE, ImportSpecifierStyle::Js),
        };
        let (_, batch) = operation(ir, "getTasksBatch")?;
        let mut options = table_options();
        let mut refusals = Vec::new();

        options.with_item_validators = with_items;

        let entry = route_entry(
            ir,
            batch,
            &location_of(ir, "getTasksBatch")?,
            &mut validators,
            &options,
            &mut refusals,
        )?;

        Ok((
            source_of(&entry),
            refusals.into_iter().map(|refusal| refusal.code).collect(),
        ))
    };
    let (with_key, refusals) = entry_of(&ir, true)?;

    assert!(
        with_key.contains(r#""tableKeyProperty": "taskId""#),
        "{with_key}"
    );
    assert!(
        with_key.contains(r#""itemValidator": validators"#),
        "{with_key}"
    );
    assert_eq!(refusals, [] as [String; 0]);
    assert!(!entry_of(&ir, false)?.0.contains("itemValidator"));

    let keyless = edited(|document| {
        let index = operation_index(document, "getTasksBatch")?;

        json_at_mut(document, &format!("/operations/{index}/resource"))?
            .as_object_mut()
            .ok_or("no object")?
            .remove("idProperty");

        Ok(())
    })?;
    let (without_key, refusals) = entry_of(&keyless, false)?;

    assert!(!without_key.contains("tableKeyProperty"));
    assert_eq!(refusals, ["operation.table.idProperty.missing"]);

    Ok(())
}

#[test]
fn a_threshold_beyond_2_pow_53_is_written_as_ecmascript_number_text() -> TestResult {
    let ir = tasks_ir()?;
    let link = validators_link(&ir, "standard-schema")?;

    for (threshold, written) in [
        (1e21, "1e+21"),
        (1_152_921_504_606_846_976.0, "1152921504606847000"),
        (1024.0, "1024"),
    ] {
        let mut options = table_options();

        options.compression = CompressionOption::Threshold {
            threshold_bytes: FiniteNumber::new(threshold).ok_or("not finite")?,
        };

        let text = route_table_source(
            &ir,
            &link,
            FROM_FILE,
            &options,
            &mut Vec::new(),
            &mut Vec::new(),
        )?;

        assert!(
            text.contains(&format!(
                r#""compression": {{ "thresholdBytes": {written} }}"#
            )),
            "{written}"
        );
    }

    Ok(())
}

#[test]
fn the_route_table_orders_the_routes_by_specificity_and_applies_the_mount() -> TestResult {
    let ir = tasks_ir()?;
    let link = validators_link(&ir, "standard-schema")?;
    let mut options = table_options();

    options.mount = "/api".to_owned();
    options.compression = CompressionOption::Threshold {
        threshold_bytes: FiniteNumber::from_i64(9_007_199_254_740_991),
    };

    let mut refusals = Vec::new();
    let mut warnings = Vec::new();
    let text = route_table_source(
        &ir,
        &link,
        FROM_FILE,
        &options,
        &mut refusals,
        &mut warnings,
    )?;
    let position = |needle: &str| text.find(needle).ok_or(format!("no {needle}"));

    assert!(
        position(r#""path": "/api/v1/channels/{channelId}/tasks/search""#)?
            < position(r#""path": "/api/v1/channels/{channelId}/tasks/{taskId}""#)?
    );
    assert!(text.contains(r#""basePaths": ["/api/v1", "/api/v1/hooks"]"#));
    assert!(text.contains(r#""compression": { "thresholdBytes": 9007199254740991 }"#));
    assert!(text.contains(r#""hookCheck": "error""#));
    assert_eq!(refusals, []);
    assert_eq!(warnings.len(), 8);

    Ok(())
}

#[test]
fn a_class_validator_table_adds_its_calls_and_imports() -> TestResult {
    let ir = tasks_ir()?;
    let link = validators_link(&ir, "class-validator")?;
    let mut refusals = Vec::new();
    let mut warnings = Vec::new();
    let text = route_table_source(
        &ir,
        &link,
        FROM_FILE,
        &table_options(),
        &mut refusals,
        &mut warnings,
    )?;

    assert!(text.contains(r#"import { plainToInstance } from "class-transformer";"#));
    assert!(text.contains(
        r#"import { STRICT_VALIDATION_OPTIONS } from "../validators/validation-options.js";"#
    ));
    assert!(text.contains(", \"classValidator\": { plainToInstance, validate, getMetadataStorage, options: STRICT_VALIDATION_OPTIONS } };"));

    Ok(())
}

#[test]
fn absolute_urls_are_refused() -> TestResult {
    let ir = reference_ir_with("tasksAbsoluteUrls", |_| Ok(()))?;
    let link = validators_link(&ir, "standard-schema")?;
    let mut refusals = Vec::new();
    let mut warnings = Vec::new();

    route_table_source(
        &ir,
        &link,
        FROM_FILE,
        &table_options(),
        &mut refusals,
        &mut warnings,
    )?;

    assert!(codes(&refusals).contains(&"wire.urls.absolute.unsupported"));

    Ok(())
}
