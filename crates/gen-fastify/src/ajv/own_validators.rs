//! The Ajv validators of one api, written under the boundary's `validators/` directory when the
//! entry gives no `validators` link: the JSON Schema of each validator, wrapped by the Ajv
//! adapter.

use seampact_family_node_server::{OwnValidators, OwnValidatorsLibrary, own_validators_files};
use seampact_family_validators::{ValidatorsOptions, plan_validators_layout};
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_plan::validators::{
    ObjectPlan, OperationInputPlan, SchemasById, ValidatorsPlan, plan_validators,
};
use seampact_target::{ImportSpecifierStyle, Refusal, Refused, TargetFailure};

use super::json_schema::{object_schema, operation_input_schema};
use super::support::{AJV_STANDARD_SCHEMA, AJV_SUPPORT_MODULE, ajv_support_source};

/// The Ajv library: its support module and the JSON Schema it renders.
struct AjvLibrary {
    support_source: String,
}

impl OwnValidatorsLibrary for AjvLibrary {
    fn support_module(&self) -> &str {
        AJV_SUPPORT_MODULE
    }

    fn support_source(&self) -> &str {
        &self.support_source
    }

    fn adapter_export(&self) -> &str {
        AJV_STANDARD_SCHEMA
    }

    fn object_validator(
        &self,
        object: &ObjectPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure> {
        object_schema(object, schemas).map(JsonValue::Object)
    }

    fn operation_input_validator(
        &self,
        operation: &OperationInputPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure> {
        operation_input_schema(operation, schemas).map(JsonValue::Object)
    }
}

/// The own validators of `ir`, or nothing with the refusals pushed. The Ajv validators take no
/// option.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a plan the renderer cannot render.
pub fn ajv_own_validators(
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
    _options: ValidatorsOptions,
    style: ImportSpecifierStyle,
) -> Result<Option<OwnValidators>, TargetFailure> {
    own_validators_files(
        ir,
        planned_validators(ir)?,
        &AjvLibrary {
            support_source: ajv_support_source(),
        },
        style,
        refusals,
    )
}

/// The plan, or its refusals; a failure that is no refusal goes up.
fn planned_validators(ir: &ContractIr) -> Result<Result<ValidatorsPlan, Refused>, TargetFailure> {
    let planned = plan_validators_layout(ir).and_then(|layout| plan_validators(ir, layout));

    match planned {
        Ok(plan) => Ok(Ok(plan)),
        Err(TargetFailure::Refused(refused)) => Ok(Err(refused)),
        Err(failure) => Err(failure),
    }
}
