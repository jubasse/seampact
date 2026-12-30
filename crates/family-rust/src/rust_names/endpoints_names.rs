//! The Rust names of the handler traits of an api: one per resource, and one per surface for what belongs to none.

use indexmap::{IndexMap, IndexSet};
use seampact_code_model::endpoints_owner;
use seampact_ir::ContractIr;
use seampact_naming::Role;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use super::{NO_SEGMENT_CODE, Scope};

/// The trait of the handlers of one resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointsNames {
    /// The words of the resource, or of the surface, for the docs of the trait.
    pub owner: String,
    /// The trait.
    pub trait_name: String,
    /// The ids of its operations.
    pub operations: IndexSet<String>,
}

pub(super) fn endpoints_names(
    ir: &ContractIr,
    refusals: &mut Refusals,
) -> Result<Vec<EndpointsNames>, TargetFailure> {
    let mut traits = Scope::new("resource");
    let mut endpoints_by_owner: IndexMap<Vec<String>, EndpointsNames> = IndexMap::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());
        let Some(owner) = endpoints_owner(ir, operation)? else {
            refusals.inconsistent(
                NO_SEGMENT_CODE,
                "The operation has neither a resource nor a surface with a name segment",
                &at.below(&["surface"]),
            );

            continue;
        };

        if let Some(endpoints) = endpoints_by_owner.get_mut(&owner) {
            endpoints.operations.insert(operation.id.to_string());

            continue;
        }

        let member = if operation.resource.is_some() {
            "resource"
        } else {
            "surface"
        };

        if let Some(trait_name) =
            traits.type_name(&owner, Role::Endpoints, at.below(&[member]), refusals)
        {
            let endpoints = EndpointsNames {
                owner: owner.join(" "),
                trait_name,
                operations: IndexSet::from([operation.id.to_string()]),
            };

            endpoints_by_owner.insert(owner, endpoints);
        }
    }

    Ok(endpoints_by_owner.into_values().collect())
}
