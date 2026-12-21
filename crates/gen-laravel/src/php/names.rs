//! Every PHP name the target writes for one api, computed once (`PhpLayout.php`): the shared
//! names of the api layout, the `FormRequest`s beside each operation's input in the root
//! namespace, then the Laravel placement under `<namespace>\Laravel`, so a declared schema and
//! a placement class never share a namespace. Two classes taking one name are refused by name.

use indexmap::IndexMap;
use seampact_code_model::{ApiLayout, PHP, PHP_LARAVEL, identifier_of};
use seampact_diagnostics::InternalError;
use seampact_family_php::{LARAVEL_RUNTIME, RuntimeClasses};
use seampact_ir::{ContractIr, Operation};
use seampact_naming::Role;
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::{ClassRole, PLACEMENT_NAMESPACE_SEGMENT};
use crate::php::json_api_resource::{JsonApiCollection, json_api_collections};

const REQUEST_SEGMENT: &str = "request";

/// The names of one api's classes.
#[derive(Debug, Clone)]
pub(crate) struct LaravelNames {
    /// The layout, with the placement classes, the requests and the identities claimed.
    pub layout: ApiLayout,
    classes: Vec<(ClassRole, String)>,
    requests: IndexMap<String, String>,
    json_api_resources: Vec<(JsonApiCollection, String)>,
    runtime: RuntimeClasses,
}

impl LaravelNames {
    /// Claims the placement classes, the request of each kept operation that has names, and
    /// the identities under `<namespace>\Laravel` in `layout`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub(crate) fn claim(
        ir: &ContractIr,
        kept: &KeptForms,
        layout: ApiLayout,
        refusals: &mut Refusals,
    ) -> Result<Self, TargetFailure> {
        let mut layout = layout.with_style(PHP_LARAVEL.style);
        let namespace = layout.namespace().to_owned();
        let laravel_namespace = format!("{namespace}\\{PLACEMENT_NAMESPACE_SEGMENT}");
        let api_type_name = layout.api_type_name().to_owned();
        let api_name_at = IrLocation::root().below(&["api", "name"]);
        let mut classes = Vec::with_capacity(ClassRole::ALL.len());

        for role in ClassRole::ALL {
            let class_name = format!("{laravel_namespace}\\{}", role.class_name(&api_type_name));

            classes.push((
                role,
                layout.claim(&class_name, role.owner(), &api_name_at, refusals),
            ));
        }

        let mut requests = IndexMap::new();

        for kept_operation in &kept.operations {
            let Some(operation) = ir.operations.get(kept_operation.index) else {
                continue;
            };

            if layout.operation(operation.id.as_str()).is_none() {
                continue;
            }

            let class_name = format!("{namespace}\\{}", request_identifier(operation)?);
            let at = IrLocation::operation_location(kept_operation.index, operation.id.clone())
                .below(&["name"]);
            let claimed = layout.claim(
                &class_name,
                &format!("the FormRequest of operation '{}'", operation.id),
                &at,
                refusals,
            );

            requests.insert(operation.id.to_string(), claimed);
        }

        layout.claim_identities(ir, kept, &laravel_namespace, refusals)?;

        let mut json_api_resources = Vec::new();

        for collection in json_api_collections(ir, kept)? {
            let class_name = format!("{namespace}\\{}", collection.class_name());
            let claimed = layout.claim(
                &class_name,
                &format!(
                    "the JSON:API resource of collection '{}'",
                    collection.resource_type
                ),
                &api_name_at,
                refusals,
            );

            json_api_resources.push((collection, claimed));
        }

        Ok(Self {
            layout,
            classes,
            requests,
            json_api_resources,
            runtime: RuntimeClasses::new(&LARAVEL_RUNTIME),
        })
    }

    /// The class of `role`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when the role was not claimed.
    pub(crate) fn class_of(&self, role: ClassRole) -> Result<&str, TargetFailure> {
        self.classes
            .iter()
            .find(|(known, _)| *known == role)
            .map(|(_, class_name)| class_name.as_str())
            .ok_or_else(|| InternalError::new(format!("The role {role:?} has no class.")).into())
    }

    /// The `FormRequest` of a kept operation.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when the operation is not a kept one with names.
    pub(crate) fn request(&self, operation_id: &str) -> Result<&str, TargetFailure> {
        self.requests
            .get(operation_id)
            .map(String::as_str)
            .ok_or_else(|| {
                InternalError::new(format!(
                    "The operation '{operation_id}' has no FormRequest name; it is not a kept operation with names."
                ))
                .into()
            })
    }

    /// Every `FormRequest` by operation id.
    pub(crate) fn requests(&self) -> &IndexMap<String, String> {
        &self.requests
    }

    /// The JSON:API resource class of each collection the pack renders.
    pub(crate) fn json_api_resources(&self) -> &[(JsonApiCollection, String)] {
        &self.json_api_resources
    }

    /// The JSON:API resource class of the collection of `resource_type`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when no resource class was claimed for the collection.
    pub(crate) fn json_api_resource_class(
        &self,
        resource_type: &str,
    ) -> Result<&str, TargetFailure> {
        self.json_api_resources
            .iter()
            .find(|(collection, _)| collection.resource_type == resource_type)
            .map(|(_, class_name)| class_name.as_str())
            .ok_or_else(|| {
                InternalError::new(format!(
                    "The collection '{resource_type}' has no JSON:API resource class."
                ))
                .into()
            })
    }

    /// The full name of the runtime class `simple_name`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when no runtime package holds the class.
    pub(crate) fn runtime(&self, simple_name: &str) -> Result<String, TargetFailure> {
        self.runtime.name(simple_name)
    }
}

fn request_identifier(operation: &Operation) -> Result<String, TargetFailure> {
    let mut segments = operation.name.segments.clone();

    segments.push(REQUEST_SEGMENT.to_owned());

    identifier_of(&PHP, &segments, Role::Schema, None)
}
