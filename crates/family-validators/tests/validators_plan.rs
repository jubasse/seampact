//! The validators plan under the layout this library plans, on the reference contract with one
//! edit each.

use seampact_family_validators::{plan_validators_layout, validators_descriptor};
use seampact_ir::ContractIr;
use seampact_plan::validators::{
    ScalarBase, ScalarCheck, ScalarPlan, TypePlan, ValidatorsPlan, plan_validators,
};
use seampact_target::{LinkStyle, TargetFailure};
use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with, refusals_of};
use serde_json::{Value, json};

/// The reference contract every test edits.
const TASKS_API: &str = "tasks";

/// The schema the single-property tests plan.
const SCHEMA_ID: &str = "Preferences";

/// The reference contract reduced to `Preferences`, read in the input direction, with `property`
/// as its only member.
fn single_property_ir(property: &Value) -> TestResult<ContractIr> {
    reference_ir_with(TASKS_API, |document| {
        let schemas = json_at_mut(document, "/schemas")?;
        let mut schema = schemas
            .get(SCHEMA_ID)
            .cloned()
            .ok_or("the reference has no Preferences schema")?;
        let mut member = schema
            .pointer("/properties/0")
            .cloned()
            .ok_or("Preferences has no property")?;
        let member_fields = member.as_object_mut().ok_or("a property is an object")?;

        member_fields.insert("name".to_owned(), json!("value"));
        member_fields.insert("optional".to_owned(), json!(false));
        member_fields.extend(
            property
                .as_object()
                .ok_or("a property is an object")?
                .clone(),
        );

        let schema_fields = schema.as_object_mut().ok_or("a schema is an object")?;

        schema_fields.insert("directions".to_owned(), json!(["input"]));
        schema_fields.insert("properties".to_owned(), json!([member]));
        *schemas = json!({ SCHEMA_ID: schema });
        *json_at_mut(document, "/operations")? = json!([]);

        Ok(())
    })
}

fn plan_of(ir: &ContractIr) -> Result<ValidatorsPlan, TargetFailure> {
    plan_validators(ir, plan_validators_layout(ir)?)
}

/// The plan of the only property of `Preferences`.
fn property_plan(property: &Value) -> TestResult<TypePlan> {
    let plan = plan_of(&single_property_ir(property)?)?;
    let [schema] = plan.schema_modules.input.as_slice() else {
        return Err("the input module holds one schema".into());
    };
    let [field] = schema.object.fields.as_slice() else {
        return Err("the schema holds one field".into());
    };

    Ok(field.r#type.clone())
}

fn stepped_scalar(scalar_type: &str, multiple_of: &str) -> Value {
    json!({
        "nullable": false,
        "type": { "kind": "scalar", "type": scalar_type, "refinements": { "multipleOf": multiple_of } }
    })
}

fn refusal_codes(property: &Value) -> TestResult<Vec<String>> {
    let failure = plan_of(&single_property_ir(property)?)
        .err()
        .ok_or("the plan was refused")?;

    Ok(refusals_of(failure)?
        .into_iter()
        .map(|refusal| refusal.code)
        .collect())
}

#[test]
fn a_nullable_opaque_property_plans_a_nullable_unknown() -> TestResult {
    let plan = property_plan(
        &json!({ "nullable": true, "type": { "kind": "opaque", "reason": "free", "origin": { "layer": "api", "pointer": "/x" } } }),
    )?;

    assert_eq!(plan, TypePlan::Unknown { nullable: true });

    Ok(())
}

#[test]
fn a_nullable_opaque_array_item_plans_a_nullable_unknown() -> TestResult {
    let opaque = json!({ "kind": "opaque", "nullable": true, "reason": "free", "origin": { "layer": "api", "pointer": "/x" } });
    let plan =
        property_plan(&json!({ "nullable": false, "type": { "kind": "array", "items": opaque } }))?;

    let TypePlan::Array { items, .. } = plan else {
        return Err("an array plan".into());
    };

    assert_eq!(*items, TypePlan::Unknown { nullable: true });

    Ok(())
}

#[test]
fn a_plain_opaque_property_plans_a_non_nullable_unknown() -> TestResult {
    let plan = property_plan(
        &json!({ "nullable": false, "type": { "kind": "opaque", "reason": "free", "origin": { "layer": "api", "pointer": "/x" } } }),
    )?;

    assert_eq!(plan, TypePlan::Unknown { nullable: false });

    Ok(())
}

#[test]
fn an_integer_step_checks_the_exact_integer_step() -> TestResult {
    for (literal, integer_step) in [
        ("0.07", "7"),
        ("0.00001", "1"),
        ("0.0000001", "1"),
        ("2.5", "5"),
        ("5", "5"),
    ] {
        let plan = property_plan(&stepped_scalar("integer", literal))?;

        assert_eq!(
            plan,
            TypePlan::Scalar(ScalarPlan {
                base: ScalarBase::Integer,
                checks: vec![ScalarCheck::MultipleOf {
                    literal: literal.to_owned(),
                    integer_step: integer_step.to_owned(),
                    message: format!("Expected a multiple of {literal}."),
                }],
            }),
            "{literal}"
        );
    }

    Ok(())
}

#[test]
fn a_step_on_a_number_is_refused_by_name_as_the_compiler_refuses_it() -> TestResult {
    assert_eq!(
        refusal_codes(&stepped_scalar("number", "0.5"))?,
        ["scalar.multipleOf.misplaced"]
    );

    Ok(())
}

#[test]
fn a_zero_step_is_refused_by_name() -> TestResult {
    assert_eq!(
        refusal_codes(&stepped_scalar("integer", "0"))?,
        ["scalar.multipleOf.notPositive"]
    );

    Ok(())
}

#[test]
fn a_nullable_property_that_is_not_opaque_is_refused() -> TestResult {
    let property = json!({ "nullable": true, "type": { "kind": "scalar", "type": "string", "refinements": {} } });

    assert_eq!(refusal_codes(&property)?, ["type.nullable.unsupported"]);

    Ok(())
}

#[test]
fn an_input_object_refuses_unknown_keys_and_an_output_strips_them() -> TestResult {
    let ir = reference_ir_with(TASKS_API, |_| Ok(()))?;
    let plan = plan_of(&ir).or_else(|failure| -> TestResult<ValidatorsPlan> {
        Err(format!(
            "the reference plan was refused: {:?}",
            refusals_of(failure)?
        )
        .into())
    })?;

    let input_keys: Vec<_> = plan
        .schema_modules
        .input
        .iter()
        .map(|schema| schema.object.unknown_keys)
        .collect();
    let output_keys: Vec<_> = plan
        .schema_modules
        .output
        .iter()
        .map(|schema| schema.object.unknown_keys)
        .collect();

    assert!(!input_keys.is_empty() && !output_keys.is_empty());
    assert!(input_keys.iter().all(|keys| keys.as_str() == "refuse"));
    assert!(output_keys.iter().all(|keys| keys.as_str() == "strip"));
    assert_eq!(plan.operation_inputs.len(), ir.operations.len());

    Ok(())
}

#[test]
fn describes_the_export_of_each_schema_direction_and_operation() -> TestResult {
    let ir = reference_ir_with(TASKS_API, |_| Ok(()))?;
    let layout = plan_validators_layout(&ir)?;

    let descriptor = validators_descriptor(&ir, &layout, LinkStyle::StandardSchema)?;
    let task = descriptor.schemas.get("Task").ok_or("no Task")?;

    assert_eq!(
        task.output
            .as_ref()
            .map(|export| (export.module.as_str(), export.export.as_str())),
        Some(("schemas/output", "TaskSchema"))
    );
    assert_eq!(descriptor.operations.len(), ir.operations.len());

    Ok(())
}
