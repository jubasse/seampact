//! The `VineJS` validators of one api, written under the boundary's `validators/` directory when
//! the entry gives no `validators` link: the shape of each validator, which the `VineJS` adapter
//! builds into a `VineJS` schema with the rules the `rules` option chooses.

use seampact_family_node_server::{
    OwnValidators, OwnValidatorsLibrary, own_validators_files, planned_or_refused,
};
use seampact_family_typescript::copied_module_source;
use seampact_family_validators::{RulesMode, ValidatorsOptions, plan_validators_layout};
use seampact_ir::ContractIr;
use seampact_json::JsonValue;
use seampact_plan::validators::{
    ObjectPlan, OperationInputPlan, SchemasById, ValidatorsPlan, plan_validators_within_wire_names,
};
use seampact_target::{ImportSpecifierStyle, Refusal, Refused, TargetFailure};

use super::path_keys::VINE_WIRE_NAME_LIMIT;
use super::shape::{object_shape, operation_input_shape};
use super::support::{VINE_STANDARD_SCHEMA, VINE_SUPPORT_MODULE, VINE_SUPPORT_SOURCE};

/// The `VineJS` library: its support module and the shapes it renders under one `rules` mode.
struct VineLibrary {
    rules: RulesMode,
    support_source: String,
}

impl OwnValidatorsLibrary for VineLibrary {
    fn support_module(&self) -> &str {
        VINE_SUPPORT_MODULE
    }

    fn support_source(&self) -> &str {
        &self.support_source
    }

    fn adapter_export(&self) -> &str {
        VINE_STANDARD_SCHEMA
    }

    fn object_validator(
        &self,
        object: &ObjectPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure> {
        object_shape(object, schemas, self.rules)
    }

    fn operation_input_validator(
        &self,
        operation: &OperationInputPlan,
        schemas: &SchemasById<'_>,
    ) -> Result<JsonValue, TargetFailure> {
        operation_input_shape(operation, schemas, self.rules)
    }
}

/// The own validators of `ir`, or nothing with the refusals pushed.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a plan the renderer cannot render.
pub fn vine_own_validators(
    ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
    options: ValidatorsOptions,
    style: ImportSpecifierStyle,
) -> Result<Option<OwnValidators>, TargetFailure> {
    let planned = planned_validators(ir)?;

    own_validators_files(
        ir,
        planned,
        &VineLibrary {
            rules: options.rules,
            support_source: copied_module_source(VINE_SUPPORT_SOURCE, style),
        },
        style,
        refusals,
    )
}

/// The plan within the wire names `VineJS` holds, or its refusals; a failure that is no refusal
/// goes up.
fn planned_validators(ir: &ContractIr) -> Result<Result<ValidatorsPlan, Refused>, TargetFailure> {
    planned_or_refused(
        plan_validators_layout(ir).and_then(|layout| {
            plan_validators_within_wire_names(ir, layout, &VINE_WIRE_NAME_LIMIT)
        }),
    )
}
