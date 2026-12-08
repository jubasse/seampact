//! The names of one api's API Platform classes (`ApiPlatformPlacement.php`), claimed beside the
//! Symfony placement's under `<namespace>\ApiPlatform`: one resource per endpoints interface,
//! named after its resource, one processor per operation, named after its input, and the api's
//! reply decorator.

use indexmap::IndexMap;
use seampact_code_model::ApiLayout;
use seampact_diagnostics::InternalError;
use seampact_gen_symfony::FlavourClaim;
use seampact_ir::Operation;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::{
    PLACEMENT_NAMESPACE_SEGMENT, processor_name, resource_group_name, resource_short_name,
};

const REPLY_DECORATOR_SUFFIX: &str = "ReplyDecorator";
const RESOURCE_SUFFIX: &str = "Resource";
const PROCESSOR_SUFFIX: &str = "Processor";

/// One endpoints interface and what API Platform writes for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceGroup {
    /// The resource class.
    pub resource_class: String,
    /// The API Platform short name of the resource.
    pub short_name: String,
    /// The ids of its operations, in the order the placement keeps them.
    pub operation_ids: Vec<String>,
}

/// The classes the api-platform target claimed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ApiPlatformPlacement {
    reply_decorator_class: String,
    groups: IndexMap<String, ResourceGroup>,
    processors: IndexMap<String, String>,
}

impl ApiPlatformPlacement {
    /// The api's reply decorator class.
    pub(crate) fn reply_decorator_class(&self) -> &str {
        &self.reply_decorator_class
    }

    /// Each endpoints interface with its resource, in the order of their first operation.
    pub(crate) fn groups(&self) -> impl Iterator<Item = (&str, &ResourceGroup)> {
        self.groups
            .iter()
            .map(|(endpoints, group)| (endpoints.as_str(), group))
    }

    /// The processor class of the operation `operation_id`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when the operation has no processor.
    pub(crate) fn processor_class(&self, operation_id: &str) -> Result<&str, TargetFailure> {
        self.processors
            .get(operation_id)
            .map(String::as_str)
            .ok_or_else(|| {
                InternalError::new(format!(
                    "The operation '{operation_id}' has no API Platform processor."
                ))
                .into()
            })
    }
}

/// Claims the reply decorator, the resource of each endpoints interface and the processor of
/// each operation of `claim` in `layout`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation the layout holds no names of.
pub(crate) fn claim_placement(
    claim: &FlavourClaim<'_>,
    layout: &mut ApiLayout,
    refusals: &mut Refusals,
) -> Result<ApiPlatformPlacement, TargetFailure> {
    let namespace = format!("{}\\{PLACEMENT_NAMESPACE_SEGMENT}", layout.namespace());
    let api_type_name = layout.api_type_name().to_owned();
    let reply_decorator_class = layout.claim(
        &format!("{namespace}\\{api_type_name}{REPLY_DECORATOR_SUFFIX}"),
        "the api's reply decorator",
        &IrLocation::root().below(&["api", "name"]),
        refusals,
    );
    let mut operations_by_endpoints: IndexMap<String, Vec<&Operation>> = IndexMap::new();
    let mut resource_classes: IndexMap<String, String> = IndexMap::new();
    let mut processors = IndexMap::new();

    for placed in claim.operations {
        let operation = placed.operation;
        let names = layout.operation(operation.id.as_str()).ok_or_else(|| {
            InternalError::new(format!(
                "The operation '{}' has no PHP names; it is not a kept operation.",
                operation.id
            ))
        })?;
        let (endpoints, input) = (names.endpoints.clone(), names.input.clone());
        let at =
            IrLocation::operation_location(placed.index, operation.id.clone()).below(&["name"]);

        operations_by_endpoints
            .entry(endpoints.clone())
            .or_default()
            .push(operation);

        if !resource_classes.contains_key(&endpoints) {
            let resource_class = layout.claim(
                &format!(
                    "{namespace}\\{}{RESOURCE_SUFFIX}",
                    resource_group_name(&endpoints)
                ),
                &format!("the API Platform resource of '{endpoints}'"),
                &at,
                refusals,
            );

            resource_classes.insert(endpoints, resource_class);
        }

        let processor_class = layout.claim(
            &format!("{namespace}\\{}{PROCESSOR_SUFFIX}", processor_name(&input)),
            &format!("the API Platform processor of operation '{}'", operation.id),
            &at,
            refusals,
        );

        processors.insert(operation.id.to_string(), processor_class);
    }

    let groups = operations_by_endpoints
        .into_iter()
        .filter_map(|(endpoints, operations)| {
            let resource_class = resource_classes.get(&endpoints)?.clone();
            let group = ResourceGroup {
                resource_class,
                short_name: resource_short_name(&endpoints, &operations),
                operation_ids: operations
                    .iter()
                    .map(|operation| operation.id.to_string())
                    .collect(),
            };

            Some((endpoints, group))
        })
        .collect();

    Ok(ApiPlatformPlacement {
        reply_decorator_class,
        groups,
        processors,
    })
}
