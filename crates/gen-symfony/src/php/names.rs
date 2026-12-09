//! Every PHP name the target writes for one api, computed once (`SymfonyPlacement.php`): the
//! shared names of the api layout, then the Symfony placement under `<namespace>\Symfony`, the
//! input constraint and its validator beside the name of each kept operation's input, and the
//! identities. Two classes taking one name are refused by name.

use indexmap::IndexMap;
use seampact_code_model::{ApiLayout, PHP, short_name_of};
use seampact_diagnostics::InternalError;
use seampact_family_php::{RuntimeClasses, SYMFONY_RUNTIME};
use seampact_ir::{ContractIr, Operation};
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::{ClassRole, PLACEMENT_NAMESPACE_SEGMENT};

const CONSTRAINT_SUFFIX: &str = "Constraint";
const VALIDATOR_SUFFIX: &str = "Validator";
const API_KEY_SEPARATOR: &str = "_";
const CONFIGURATION_ALIAS_PREFIX: &str = "seampact_";

/// A kept operation with the names the layout gives it.
#[derive(Debug, Clone, Copy)]
pub struct PlacedOperation<'ir> {
    /// Its position in the IR.
    pub index: usize,
    /// The operation.
    pub operation: &'ir Operation,
}

/// Whether the target generates the interface the app implements to add input rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputRulesSupport {
    /// The placement claims the input rules interface.
    Accepted,
    /// The target refuses app input rules by name, so the placement has no such interface.
    Refused,
}

/// The names of one api's classes.
#[derive(Debug, Clone)]
pub struct SymfonyNames {
    /// The layout, with the placement classes, the constraints and the identities claimed.
    pub layout: ApiLayout,
    api_key: String,
    classes: Vec<(ClassRole, String)>,
    constraints: IndexMap<String, (String, String)>,
    runtime: RuntimeClasses,
}

impl SymfonyNames {
    /// Claims the placement classes, the constraint and validator of each kept operation that has
    /// names, and the identities under `<namespace>\Symfony` in `layout`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub(crate) fn claim(
        ir: &ContractIr,
        kept: &KeptForms,
        mut layout: ApiLayout,
        input_rules: InputRulesSupport,
        refusals: &mut Refusals,
    ) -> Result<Self, TargetFailure> {
        let symfony_namespace = format!("{}\\{PLACEMENT_NAMESPACE_SEGMENT}", layout.namespace());
        let api_type_name = layout.api_type_name().to_owned();
        let api_name_at = IrLocation::root().below(&["api", "name"]);
        let mut classes = Vec::with_capacity(ClassRole::ALL.len());

        for role in ClassRole::ALL {
            if role == ClassRole::InputRules && input_rules == InputRulesSupport::Refused {
                continue;
            }

            let class_name = format!("{symfony_namespace}\\{}", role.class_name(&api_type_name));

            classes.push((
                role,
                layout.claim(&class_name, role.owner(), &api_name_at, refusals),
            ));
        }

        let mut constraints = IndexMap::new();

        for kept_operation in &kept.operations {
            let Some(operation) = ir.operations.get(kept_operation.index) else {
                continue;
            };
            let Some(operation_names) = layout.operation(operation.id.as_str()) else {
                continue;
            };
            let constraint = format!(
                "{symfony_namespace}\\{}{CONSTRAINT_SUFFIX}",
                short_name_of(&PHP, &operation_names.input)
            );
            let at = IrLocation::operation_location(kept_operation.index, operation.id.clone())
                .below(&["name"]);
            let claimed_constraint = layout.claim(
                &constraint,
                &format!("the input constraint of operation '{}'", operation.id),
                &at,
                refusals,
            );
            let claimed_validator = layout.claim(
                &format!("{constraint}{VALIDATOR_SUFFIX}"),
                &format!(
                    "the input constraint validator of operation '{}'",
                    operation.id
                ),
                &at,
                refusals,
            );

            constraints.insert(
                operation.id.to_string(),
                (claimed_constraint, claimed_validator),
            );
        }

        layout.claim_identities(ir, kept, &symfony_namespace, refusals)?;

        let api_key = ir.api.name.segments.join(API_KEY_SEPARATOR).to_lowercase();

        Ok(Self {
            layout,
            api_key,
            classes,
            constraints,
            runtime: RuntimeClasses::new(&SYMFONY_RUNTIME),
        })
    }

    /// The api key: the lower-case words of the api's name joined by `_`.
    #[must_use]
    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// The name of the api's bundle configuration, `seampact_<api key>`.
    pub(crate) fn configuration_alias(&self) -> String {
        format!("{CONFIGURATION_ALIAS_PREFIX}{}", self.api_key)
    }

    /// The class of `role`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when the role was not claimed.
    pub fn class_of(&self, role: ClassRole) -> Result<&str, TargetFailure> {
        self.classes
            .iter()
            .find(|(known, _)| *known == role)
            .map(|(_, class_name)| class_name.as_str())
            .ok_or_else(|| InternalError::new(format!("The role {role:?} has no class.")).into())
    }

    /// The input rules interface, `None` for a target that refuses app input rules.
    #[must_use]
    pub fn input_rules(&self) -> Option<&str> {
        self.classes
            .iter()
            .find(|(known, _)| *known == ClassRole::InputRules)
            .map(|(_, class_name)| class_name.as_str())
    }

    /// The input constraint and its validator of a kept operation.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when the operation is not a kept one with names.
    pub(crate) fn input_constraint(
        &self,
        operation_id: &str,
    ) -> Result<(&str, &str), TargetFailure> {
        self.constraints
            .get(operation_id)
            .map(|(constraint, validator)| (constraint.as_str(), validator.as_str()))
            .ok_or_else(|| {
                InternalError::new(format!(
                    "The operation '{operation_id}' has no input constraint; it is not a kept operation."
                ))
                .into()
            })
    }

    /// The full name of the runtime class `simple_name`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when no runtime package holds the class.
    pub fn runtime(&self, simple_name: &str) -> Result<String, TargetFailure> {
        self.runtime.name(simple_name)
    }
}

/// The kept operations that have names, each with its position in the IR.
pub(crate) fn placed_operations<'ir>(
    ir: &'ir ContractIr,
    kept: &KeptForms,
    layout: &ApiLayout,
) -> Vec<PlacedOperation<'ir>> {
    kept.operations
        .iter()
        .filter_map(|kept_operation| {
            let operation = ir.operations.get(kept_operation.index)?;

            layout.operation(operation.id.as_str())?;

            Some(PlacedOperation {
                index: kept_operation.index,
                operation,
            })
        })
        .collect()
}
