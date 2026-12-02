//! The files of a server target's own validator library, over a library that renders a marker.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
mod support;

use seampact_family_node_server::{OwnValidatorsLibrary, own_validators_files};
use seampact_family_validators::plan_validators_layout;
use seampact_json::JsonValue;
use seampact_plan::validators::{
    ObjectPlan, OperationInputPlan, SchemasById, ValidatorsPlan, plan_validators,
};
use seampact_target::{ImportSpecifierStyle, LinkStyle, Refusal, Refused, TargetFailure};
use seampact_target_testing::TestResult;
use support::tasks_ir;

struct MarkerLibrary;

impl OwnValidatorsLibrary for MarkerLibrary {
    fn support_module(&self) -> &'static str {
        "marker/support"
    }

    fn support_source(&self) -> &'static str {
        "export function adapt(rendered: unknown) { return rendered; }\n"
    }

    fn adapter_export(&self) -> &'static str {
        "adapt"
    }

    fn object_validator(
        &self,
        object: &ObjectPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure> {
        let _ = (object, schemas.len());

        Ok(JsonValue::text("object"))
    }

    fn operation_input_validator(
        &self,
        _operation: &OperationInputPlan,
        _schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure> {
        Ok(JsonValue::text("input"))
    }
}

fn tasks_plan() -> TestResult<ValidatorsPlan> {
    let ir = tasks_ir()?;

    Ok(plan_validators(&ir, plan_validators_layout(&ir)?)?)
}

#[test]
fn writes_each_module_the_support_module_the_wire_checks_and_the_index() -> TestResult {
    let ir = tasks_ir()?;
    let mut refusals: Vec<Refusal> = Vec::new();
    let own = own_validators_files(
        &ir,
        Ok(tasks_plan()?),
        &MarkerLibrary,
        ImportSpecifierStyle::Js,
        &mut refusals,
    )?
    .ok_or("no validators")?;
    let paths: Vec<&str> = own.files.iter().map(|file| file.path.as_str()).collect();

    assert_eq!(refusals, vec![]);
    assert_eq!(
        paths,
        [
            "schemas/input.ts",
            "schemas/output.ts",
            "operations/input.ts",
            "marker/support.ts",
            "wire-checks.ts",
            "index.ts",
        ]
    );
    assert_eq!(own.descriptor.style, LinkStyle::StandardSchema);

    let schemas_input = &own
        .files
        .iter()
        .find(|file| file.path == "schemas/input.ts")
        .ok_or("no input schemas")?
        .contents;

    assert!(schemas_input.starts_with("import { adapt } from \"../marker/support.js\";\n\n"));
    assert!(schemas_input.contains(" = adapt(\"object\");"));

    Ok(())
}

#[test]
fn a_refused_plan_pushes_its_refusals_and_writes_nothing() -> TestResult {
    let ir = tasks_ir()?;
    let mut refusals: Vec<Refusal> = Vec::new();
    let refused = Refused(vec![Refusal::new("a.refusal", "message", "fix")]);
    let own = own_validators_files(
        &ir,
        Err(refused),
        &MarkerLibrary,
        ImportSpecifierStyle::Js,
        &mut refusals,
    )?;

    assert_eq!(own, None);
    assert_eq!(refusals.len(), 1);

    Ok(())
}
