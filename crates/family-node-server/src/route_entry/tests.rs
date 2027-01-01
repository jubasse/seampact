//! The route table entries of an operation on the reference contract with one edit each.

use crate::access_entries::{credential_source, scope_source, value_source};
use crate::boundary_files::ignored_validators_artefact;
use crate::handler_map_module::largest_body_limit;
use crate::operation_entries::{idempotency_entry, input_entry, version_header_entry};
use crate::operation_forms::{access_extension_refusals, refuse_operation_forms};
use crate::output_shapes::output_shapes;
use crate::response_shape::served_response_shape;
use crate::route_entry::field_right_entries;
use crate::route_table_source::source_of;
use seampact_ir::{ContractIr, Operation, ResponseShape, ValueSource};
use seampact_target::IrLocation;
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

/// The field right entries of `getTask`, its right guest-enabled when `guest` holds a reason.
fn task_field_right_entries(guest: Option<&str>, direction: &str) -> TestResult<String> {
    let ir = edited(|document| {
        if let Some(reason) = guest {
            json_at_mut(document, "/rights/tasks.seeEffort")?
                .as_object_mut()
                .ok_or("no right")?
                .insert("guest".to_owned(), json!(reason));
        }

        let index = operation_index(document, "getTask")?;

        *json_at_mut(
            document,
            &format!("/operations/{index}/fieldRights/0/direction"),
        )? = json!(direction);

        Ok(())
    })?;
    let location = location_of(&ir, "getTask")?;
    let mut refusals = Vec::new();

    let entries = field_right_entries(&ir, operation(&ir, "getTask")?.1, &location, &mut refusals);

    assert_eq!(refusals, [] as [seampact_target::Refusal; 0]);

    Ok(source_of(&entries))
}

#[test]
fn only_an_output_right_open_to_guests_says_so() -> TestResult {
    let reason = Some("Anyone may read the effort.");

    assert!(task_field_right_entries(reason, "output")?.contains(r#""guest": true"#));
    assert!(!task_field_right_entries(None, "output")?.contains("guest"));
    assert!(!task_field_right_entries(reason, "input")?.contains("guest"));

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
fn names_the_warning_of_an_ignored_validators_artefact() {
    let warning = ignored_validators_artefact();

    assert_eq!(warning.code, "validators.artefact.ignored");
    assert!(
        warning
            .message
            .starts_with("The 'validators' artefact is listed")
    );
    assert!(warning.operation.is_none() && warning.member.is_none());
}
