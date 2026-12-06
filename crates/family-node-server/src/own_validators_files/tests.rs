//! The files of a server target's own validator library, over a library that renders a marker.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
use crate::own_validators_files::{OwnValidatorsLibrary, own_validators_files};
use crate::test_support::tasks_ir;
use seampact_json::JsonValue;
use seampact_plan::validators::{ObjectPlan, OperationInputPlan, SchemasById};
use seampact_target::{ImportSpecifierStyle, Refusal, Refused, TargetFailure};
use seampact_target_testing::TestResult;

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
