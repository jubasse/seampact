//! The route table entries of an operation on the reference contract with one edit each.

use seampact_family_node_server::{
    ModuleImports, PrincipalEntry, ValidatorLink, access_extension_refusals, asked_requirements,
    concurrency_fix, credential_source, idempotency_entry, ignored_validators_artefact,
    input_entry, largest_body_limit, module_file, output_shapes, principal_entry,
    refuse_operation_forms, scope_source, served_response_shape, source_of, subject_type,
    value_source, version_header_entry,
};
use seampact_ir::{ContractIr, Operation, ResponseShape, ValueSource};
use seampact_target::{ImportSpecifierStyle, IrLocation, Link, ValidatorsDescriptor};
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir_with, refusals_of,
};
use serde_json::{Value, json};

fn operation<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<(usize, &'ir Operation)> {
    let index = ir
        .operations
        .iter()
        .position(|operation| operation.id.as_str() == id)
        .ok_or_else(|| format!("no operation {id}"))?;

    let operation = ir
        .operations
        .get(index)
        .ok_or("operation index out of range")?;

    Ok((index, operation))
}

fn location_of(ir: &ContractIr, id: &str) -> TestResult<IrLocation> {
    let (index, operation) = operation(ir, id)?;

    Ok(IrLocation::operation_location(index, operation.id.clone()))
}

fn edited(edit: impl FnOnce(&mut Value) -> TestResult) -> TestResult<ContractIr> {
    reference_ir_with("tasks", edit)
}

fn edit_operation(document: &mut Value, id: &str, member: &str, value: Value) -> TestResult {
    let index = operation_index(document, id)?;

    *json_at_mut(document, &format!("/operations/{index}"))?
        .as_object_mut()
        .ok_or("no object")?
        .entry(member)
        .or_insert(Value::Null) = value;

    Ok(())
}

#[test]
fn the_input_entry_carries_the_media_the_limit_and_the_raw_flag() -> TestResult {
    let ir = edited(|_| Ok(()))?;
    let location = location_of(&ir, "createTask")?;
    let mut refusals = Vec::new();

    let entry = input_entry(operation(&ir, "createTask")?.1, &location, &mut refusals);

    assert_eq!(
        source_of(&entry),
        r#"{ "media": "application/json", "limitBytes": 1048576, "rawBody": false }"#
    );
    assert_eq!(
        source_of(&input_entry(
            operation(&ir, "getTask")?.1,
            &location,
            &mut refusals
        )),
        "undefined"
    );
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);

    Ok(())
}

#[test]
fn a_request_body_that_is_not_json_is_refused_at_its_media() -> TestResult {
    let ir = edited(|document| {
        let index = operation_index(document, "createTask")?;

        *json_at_mut(document, &format!("/operations/{index}/input/media"))? =
            json!("multipart/form-data");

        Ok(())
    })?;
    let location = location_of(&ir, "createTask")?;
    let mut refusals = Vec::new();

    let _ = input_entry(operation(&ir, "createTask")?.1, &location, &mut refusals);

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "input.media.unsupported");
    assert!(
        refusals[0]
            .message
            .contains("A 'multipart/form-data' request body")
    );
    assert!(
        refusals[0]
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/input/media"))
    );

    Ok(())
}

#[test]
fn the_idempotency_entry_names_the_headers_and_the_fingerprinted_ones() -> TestResult {
    let ir = edited(|_| Ok(()))?;
    let location = location_of(&ir, "createTask")?;
    let mut refusals = Vec::new();

    let entry = idempotency_entry(operation(&ir, "createTask")?.1, &location, &mut refusals);
    let exempt = idempotency_entry(operation(&ir, "searchTasks")?.1, &location, &mut refusals);
    let none = idempotency_entry(operation(&ir, "getTask")?.1, &location, &mut refusals);

    assert_eq!(
        source_of(&entry),
        r#"{ "header": "Idempotency-Key", "replayHeader": "Idempotency-Replayed", "lifetimeMs": 86400000, "fingerprintHeaders": [] }"#
    );
    assert_eq!(source_of(&exempt), "undefined");
    assert_eq!(source_of(&none), "undefined");
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);

    Ok(())
}

#[test]
fn idempotency_the_boundary_does_not_enforce_is_refused_but_still_written() -> TestResult {
    let ir = edited(|document| {
        let index = operation_index(document, "createTask")?;

        *json_at_mut(
            document,
            &format!("/operations/{index}/idempotency/enforce"),
        )? = json!("none");

        Ok(())
    })?;
    let location = location_of(&ir, "createTask")?;
    let mut refusals = Vec::new();

    let entry = idempotency_entry(operation(&ir, "createTask")?.1, &location, &mut refusals);

    assert!(source_of(&entry).starts_with(r#"{ "header": "Idempotency-Key""#));
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "idempotency.enforce.unsupported");
    assert!(
        refusals[0]
            .message
            .contains("Idempotency enforced by 'none'")
    );

    Ok(())
}

#[test]
fn an_unknown_idempotency_kind_is_refused_by_name() -> TestResult {
    let ir = edited(|document| {
        let index = operation_index(document, "createTask")?;

        *json_at_mut(document, &format!("/operations/{index}/idempotency"))? =
            json!({ "kind": "lease" });

        Ok(())
    })?;
    let location = location_of(&ir, "createTask")?;
    let mut refusals = Vec::new();

    let entry = idempotency_entry(operation(&ir, "createTask")?.1, &location, &mut refusals);

    assert_eq!(source_of(&entry), "undefined");
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "ir.value.unknown");
    assert!(
        refusals[0]
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/idempotency/kind"))
    );

    Ok(())
}

fn with_version(source: Value) -> TestResult<ContractIr> {
    edited(|document| {
        let index = operation_index(document, "updateTask")?;

        *json_at_mut(
            document,
            &format!("/operations/{index}/concurrency/version"),
        )? = source;

        Ok(())
    })
}

#[test]
fn a_version_read_from_a_header_is_an_entity_tag_only_for_if_match() -> TestResult {
    let if_match = with_version(json!({ "in": "header", "name": "If-Match" }))?;
    let other = with_version(json!({ "in": "header", "name": "X-Version" }))?;
    let body = edited(|_| Ok(()))?;
    let mut refusals = Vec::new();

    let entry = |ir: &ContractIr, refusals: &mut Vec<_>| -> TestResult<String> {
        let location = location_of(ir, "updateTask")?;

        Ok(source_of(&version_header_entry(
            operation(ir, "updateTask")?.1,
            &location,
            refusals,
        )))
    };

    assert_eq!(
        entry(&if_match, &mut refusals)?,
        r#"{ "name": "if-match", "entityTag": true }"#
    );
    assert_eq!(
        entry(&other, &mut refusals)?,
        r#"{ "name": "x-version", "entityTag": false }"#
    );
    assert_eq!(entry(&body, &mut refusals)?, "undefined");
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);
    assert!(
        concurrency_fix(operation(&if_match, "updateTask")?.1)
            .starts_with("Compare the If-Match version")
    );
    assert!(
        concurrency_fix(operation(&other, "updateTask")?.1)
            .starts_with("Compare the version header")
    );
    assert!(
        concurrency_fix(operation(&body, "updateTask")?.1)
            .starts_with("Compare the version in the input")
    );

    Ok(())
}

#[test]
fn a_header_version_without_its_name_is_refused() -> TestResult {
    let ir = with_version(json!({ "in": "header" }))?;
    let location = location_of(&ir, "updateTask")?;
    let mut refusals = Vec::new();

    let entry = version_header_entry(operation(&ir, "updateTask")?.1, &location, &mut refusals);

    assert_eq!(source_of(&entry), "undefined");
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "ir.concurrency.version.name");
    assert!(
        refusals[0]
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/concurrency/version"))
    );

    Ok(())
}

#[test]
fn a_scope_is_read_from_the_path_and_any_other_source_is_refused() -> TestResult {
    let location = IrLocation::root();
    let mut refusals = Vec::new();
    let source = |kind: &str, name: Option<&str>| -> TestResult<ValueSource> {
        Ok(serde_json::from_value(json!({ "in": kind, "name": name }))?)
    };

    assert_eq!(
        source_of(&scope_source(
            &source("path", Some("channelId"))?,
            &location,
            &mut refusals
        )),
        r#"{ "in": "path", "name": "channelId" }"#
    );
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);

    let _ = scope_source(&source("header", Some("x"))?, &location, &mut refusals);
    let _ = value_source(&source("body", Some("x"))?, &location, &mut refusals);
    let _ = value_source(&source("path", None)?, &location, &mut refusals);

    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(
        codes,
        [
            "scope.source.unsupported",
            "valueSource.unsupported",
            "valueSource.unsupported"
        ]
    );
    assert!(
        refusals[0]
            .message
            .contains("A scope id read from 'header'")
    );

    Ok(())
}

#[test]
fn reads_a_credential_by_its_scheme_and_refuses_the_others() -> TestResult {
    let ir = edited(|_| Ok(()))?;
    let location = IrLocation::root();
    let mut refusals = Vec::new();

    assert_eq!(
        source_of(&credential_source(&ir, "bearer", &location, &mut refusals)),
        r#"{ "scheme": "bearer", "in": "bearer", "name": undefined }"#
            .replace(", \"name\": undefined", "")
    );
    assert_eq!(
        source_of(&credential_source(
            &ir,
            "sessionCookie",
            &location,
            &mut refusals
        )),
        r#"{ "scheme": "sessionCookie", "in": "cookie", "name": "session" }"#
            .replace("\"session\"", &format!("{:?}", cookie_name(&ir)?))
    );
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);
    assert_eq!(
        source_of(&credential_source(
            &ir,
            "stripeSignature",
            &location,
            &mut refusals
        )),
        "null"
    );
    assert_eq!(
        source_of(&credential_source(&ir, "missing", &location, &mut refusals)),
        "null"
    );
    assert_eq!(refusals[0].code, "scheme.signature.unsupported");
    assert_eq!(refusals[1].code, "scheme.unresolved");
    assert_eq!(
        refusals[1].message,
        "The scheme 'missing' is not declared or not known at ."
    );

    Ok(())
}

fn cookie_name(ir: &ContractIr) -> TestResult<String> {
    match ir.schemes.get("sessionCookie") {
        Some(seampact_ir::Scheme::Cookie(cookie)) => Ok(cookie.name.clone()),
        _ => Err("no cookie scheme".into()),
    }
}

#[test]
fn writes_the_principal_validator_of_an_identity_through_the_validators_import() -> TestResult {
    let ir = edited(|_| Ok(()))?;
    let Some(seampact_ir::Identity::Credential(identity)) = ir.identities.get("user") else {
        return Err("no user identity".into());
    };
    let descriptor: ValidatorsDescriptor = serde_json::from_value(json!({
        "style": "standard-schema",
        "schemas": { "UserPrincipal": { "output": { "module": "schemas", "export": "UserPrincipalSchema" } } },
        "operations": {},
    }))?;
    let link: Link = serde_json::from_value(json!({
        "descriptor": { "kind": "validators", "style": "standard-schema", "schemas": {}, "operations": {} },
        "location": { "kind": "relative", "path": "validators" },
    }))?;
    let mut validators = ValidatorLink {
        validators: &descriptor,
        imports: ModuleImports::new(&link, "boundary/routes.ts", ImportSpecifierStyle::Js),
    };
    let mut refusals = Vec::new();

    let entry = principal_entry(
        &identity.principal,
        &mut validators,
        &IrLocation::root(),
        &mut refusals,
    );

    assert_eq!(entry.principal_schema.as_deref(), Some("UserPrincipal"));
    assert_eq!(
        entry
            .principal_validator
            .map(|expression| expression.text)
            .as_deref(),
        Some("validators0.UserPrincipalSchema")
    );
    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);

    let empty: ValidatorsDescriptor = serde_json::from_value(
        json!({ "style": "standard-schema", "schemas": {}, "operations": {} }),
    )?;
    let mut without = ValidatorLink {
        validators: &empty,
        imports: ModuleImports::new(&link, "boundary/routes.ts", ImportSpecifierStyle::Js),
    };

    assert_eq!(
        principal_entry(
            &identity.principal,
            &mut without,
            &IrLocation::root(),
            &mut refusals
        ),
        PrincipalEntry::default()
    );
    assert_eq!(refusals[0].code, "link.validators.principal.missing");

    Ok(())
}

#[test]
fn the_subject_of_a_right_is_its_resource_its_scope_or_its_own_id() -> TestResult {
    let ir = edited(|_| Ok(()))?;

    assert_eq!(subject_type(&ir, "tasks.update"), "task");
    assert_eq!(subject_type(&ir, "roles"), "channel");
    assert_eq!(
        subject_type(&ir, "preferences.digest"),
        "preferences.digest"
    );
    assert_eq!(subject_type(&ir, "undeclared"), "undeclared");

    Ok(())
}

#[test]
fn refuses_each_form_of_an_operation_the_runtime_does_not_serve() -> TestResult {
    let ir = edited(|document| {
        edit_operation(document, "health", "upstream", json!(["billing"]))?;
        edit_operation(document, "health", "features", json!(["audit"]))?;

        Ok(())
    })?;
    let location = location_of(&ir, "health")?;
    let mut refusals = Vec::new();

    refuse_operation_forms(operation(&ir, "health")?.1, &location, &mut refusals);
    refuse_operation_forms(operation(&ir, "getTask")?.1, &location, &mut Vec::new());

    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(codes, ["upstream.unsupported", "features.unsupported"]);
    assert!(
        refusals[0]
            .member
            .as_deref()
            .is_some_and(|member| member.ends_with("/upstream"))
    );

    Ok(())
}

#[test]
fn refuses_the_extension_values_of_the_rights_rules_and_scopes_some_operation_asks() -> TestResult {
    let ir = edited(|document| {
        *json_at_mut(document, "/rights/roles/extensions")? = json!({ "x-acme": { "k": 1 } });
        *json_at_mut(document, "/rules/throttle/extensions")? = json!({ "x-acme": { "k": 1 } });
        *json_at_mut(document, "/rights/preferences.digest/extensions")? =
            json!({ "x-acme": { "k": 1 } });

        Ok(())
    });
    let refusals = access_extension_refusals(&ir?);
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(
        codes,
        [
            "right.extensions.unsupported",
            "right.extensions.unsupported",
            "rule.extensions.unsupported"
        ]
    );
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/rights/preferences.digest/extensions")
    );
    assert_eq!(
        refusals[1].member.as_deref(),
        Some("/rights/roles/extensions")
    );
    assert_eq!(
        refusals[2].message,
        "An extension value of the rule 'throttle' is not generated yet."
    );

    Ok(())
}

#[test]
fn shapes_the_output_schemas_as_objects_of_leaves_refs_and_arrays() -> TestResult {
    let ir = edited(|_| Ok(()))?;
    let mut refusals = Vec::new();

    let shapes = source_of(&output_shapes(&ir, &mut refusals));

    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);
    assert!(shapes.starts_with(r#"{ "ApiForbiddenParams": { "kind": "object", "properties": { "#));
    assert!(
        !shapes.contains(r#""ApiEmptyBody""#),
        "an input-only schema is shaped"
    );
    assert!(
        shapes.contains(r#"{ "kind": "array", "items": { "kind": "ref", "schema": "Task" } }"#)
    );

    Ok(())
}

#[test]
fn an_output_property_named_proto_is_refused_instead_of_written_as_a_plain_key() -> TestResult {
    let ir = edited(|document| {
        *json_at_mut(document, "/schemas/Health/properties/0/name")? = json!("__proto__");

        Ok(())
    })?;
    let mut refusals = Vec::new();

    output_shapes(&ir, &mut refusals);

    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].code, "wire.name.proto.unsupported");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/schemas/Health/properties/0")
    );

    Ok(())
}

#[test]
fn an_output_schema_that_is_not_an_object_or_a_property_that_is_opaque_is_refused() -> TestResult {
    let ir = edited(|document| {
        *json_at_mut(document, "/schemas/Health/properties/0/type")? = json!({ "kind": "opaque", "reason": "kept as sent", "origin": { "layer": "api", "pointer": "/schemas/Health" } });
        *json_at_mut(document, "/schemas/Draft")? = json!({
            "kind": "map", "id": "Draft", "directions": ["output"],
            "name": { "role": "schema", "segments": ["draft"] },
            "values": { "kind": "scalar", "type": "string", "refinements": {} },
            "docs": {}, "extensions": {}, "examples": [], "origin": { "layer": "api", "pointer": "/schemas/Draft" },
        });

        Ok(())
    });
    let mut refusals = Vec::new();

    let _ = output_shapes(&ir?, &mut refusals);
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert!(codes.contains(&"output.schema.unsupported"), "{codes:?}");
    assert!(codes.contains(&"output.opaque.unsupported"), "{codes:?}");

    Ok(())
}

#[test]
fn serves_five_response_shapes_and_refuses_the_others_by_name() -> TestResult {
    let location = IrLocation::root();
    let mut refusals = Vec::new();
    let item = ResponseShape::known("item").ok_or("no item shape")?;
    let binary = ResponseShape::known("binary").ok_or("no binary shape")?;

    assert_eq!(
        served_response_shape(&item, &location, &mut refusals),
        Some(&item)
    );
    assert_eq!(
        served_response_shape(&binary, &location, &mut refusals),
        None
    );
    assert_eq!(refusals[0].code, "response.shape.unsupported");
    assert_eq!(refusals[0].member.as_deref(), Some("/shape"));

    let unknown = refusals_of(seampact_target::TargetFailure::Refused(
        seampact_target::Refused(refusals),
    ))?;

    assert_eq!(unknown.len(), 1);

    Ok(())
}

#[test]
fn the_largest_body_limit_is_zero_without_a_body() -> TestResult {
    let ir = edited(|_| Ok(()))?;

    assert_eq!(largest_body_limit(&ir), 2_097_152);

    let without_inputs = edited(|document| {
        for (index, _) in document["operations"]
            .clone()
            .as_array()
            .ok_or("no operations")?
            .iter()
            .enumerate()
        {
            document["operations"][index]
                .as_object_mut()
                .ok_or("no object")?
                .remove("input");
        }

        Ok(())
    })?;

    assert_eq!(largest_body_limit(&without_inputs), 0);

    Ok(())
}

#[test]
fn asks_the_requires_before_the_field_rights() -> TestResult {
    let ir = edited(|_| Ok(()))?;
    let names: Vec<String> = asked_requirements(operation(&ir, "createTask")?.1)
        .iter()
        .map(|asked| format!("{}/{}", asked.member.as_str(), asked.name))
        .collect();

    assert_eq!(
        names,
        [
            "rules/throttle",
            "rights/roles",
            "rights/roles",
            "rights/tasks.seeEffort"
        ]
    );

    Ok(())
}

#[test]
fn names_a_module_file_and_the_warning_of_an_ignored_validators_artefact() {
    let warning = ignored_validators_artefact();

    assert_eq!(module_file("handlers"), "handlers.ts");
    assert_eq!(warning.code, "validators.artefact.ignored");
    assert!(
        warning
            .message
            .starts_with("The 'validators' artefact is listed")
    );
    assert!(warning.operation.is_none() && warning.member.is_none());
}
