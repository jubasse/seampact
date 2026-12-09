//! Symfony Validator attributes on the members of the generated schema classes, for the app's
//! own `validate()` calls (`SchemaConstraints.php`). The boundary does not use these
//! attributes: it checks the decoded input with the generated input constraints. A rule no
//! attribute can write is named in the class's comment, never refused.

use seampact_code_model::{
    ApiDeclaration, Argument, Attribute, DeclarationRole, Expression, Member, PHP, Parameter,
    exported, instance, member_identifier_of,
};
use seampact_ir::{ContractIr, Property, Schema};
use seampact_plan::target_options::RulesMode;
use seampact_target::TargetFailure;

use crate::convention::{
    ConstraintArgument, ConstraintPlan, MemberConstraints, member_constraints,
};

const CONSTRAINTS_NAMESPACE: &str = "Symfony\\Component\\Validator\\Constraints";
const CONSTRAINTS_ALIAS: &str = "Assert";
const CONSTRUCTOR: &str = "__construct";

/// Adds the constraints of each member to the promoted parameter that holds it, and the rules
/// left out to the class's comment.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a type use that has no constraint or a name no member
/// identifier exists for.
pub(crate) fn add_schema_constraints(
    declarations: &mut [ApiDeclaration],
    ir: &ContractIr,
    rules: RulesMode,
) -> Result<(), TargetFailure> {
    for built in declarations.iter_mut() {
        let DeclarationRole::Schema(schema_id) = &built.role else {
            continue;
        };
        let Some(Schema::Object(schema)) = ir.schemas.get(schema_id.as_str()) else {
            continue;
        };

        for property in &schema.properties {
            let Some(member) =
                member_identifier_of(&PHP, &property.name, property.code_name.as_ref())?
            else {
                continue;
            };
            let constraints = member_constraints(property, rules)?;

            attach(built, &member, property, &constraints);
        }
    }

    Ok(())
}

fn attach(
    built: &mut ApiDeclaration,
    member: &str,
    property: &Property,
    constraints: &MemberConstraints,
) {
    let alias_prefix = (!constraints.constraints.is_empty())
        .then(|| built.names.alias(CONSTRAINTS_NAMESPACE, CONSTRAINTS_ALIAS));

    if let Some(prefix) = &alias_prefix
        && let Some(parameter) = constructor_parameter(built, member)
    {
        // The constraints come before `#[\SensitiveParameter]`, which the redaction already added.
        let constraint_attributes: Vec<Attribute> = constraints
            .constraints
            .iter()
            .map(|constraint| attribute_of(constraint, prefix))
            .collect();

        parameter.attributes.splice(0..0, constraint_attributes);
    }

    // A rule no attribute can write is named on the class, never refused.
    if !constraints.left_out.is_empty() {
        built.declaration.doc.push(format!(
            "Member '{}' has no Symfony attribute for {}.",
            property.name,
            constraints.left_out.join("; ")
        ));
    }
}

fn constructor_parameter<'built>(
    built: &'built mut ApiDeclaration,
    member: &str,
) -> Option<&'built mut Parameter> {
    built
        .declaration
        .members
        .iter_mut()
        .find_map(|candidate| match candidate {
            Member::Method(method) if method.name == CONSTRUCTOR => Some(method),
            _ => None,
        })?
        .parameters
        .iter_mut()
        .find(|parameter| parameter.name == member)
}

fn attribute_of(constraint: &ConstraintPlan, prefix: &str) -> Attribute {
    Attribute {
        name: format!("{prefix}\\{}", constraint.name),
        arguments: arguments_of(constraint, prefix),
    }
}

fn arguments_of(constraint: &ConstraintPlan, prefix: &str) -> Vec<Argument> {
    constraint
        .arguments
        .iter()
        .map(|(name, value)| Argument {
            name: Some((*name).to_owned()),
            value: value_of(value, prefix),
        })
        .collect()
}

fn value_of(value: &ConstraintArgument, prefix: &str) -> Expression {
    match value {
        ConstraintArgument::Integer(integer) => Expression::Integer(*integer),
        ConstraintArgument::Decimal(decimal) => Expression::Number(decimal.clone()),
        ConstraintArgument::Text(text) => exported(text),
        ConstraintArgument::Items(items) => Expression::List(
            items
                .iter()
                .map(|item| {
                    instance(
                        &format!("{prefix}\\{}", item.name),
                        arguments_of(item, prefix),
                    )
                })
                .collect(),
        ),
    }
}
