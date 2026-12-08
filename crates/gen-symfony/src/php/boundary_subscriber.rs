//! The boundary of the api, which the bundle registers as an event subscriber
//! (`BundleFiles.php`, `boundary`): it names the contract class, builds the input constraint of
//! each operation, and tells the runtime which attributes and checks the api has.

use seampact_code_model::{
    Argument, Declaration, Expression, InterpolatedPart, MatchArm, Modifier, PhpClassFile,
    Statement, TypeUse, Visibility, class_declaration, class_members, doc_lines, exported,
    instance, method, parameter,
};
use seampact_family_php::BootCheckSwitches;
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::{PlacedOperation, SymfonyNames};
use crate::php::syntax::{class_name_of, exclude_attribute, string_type};

const CONSTRAINT_CLASS: &str = "Symfony\\Component\\Validator\\Constraint";
const LOGIC_EXCEPTION: &str = "\\LogicException";

/// The boundary subscriber class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks or an operation with no
/// input constraint.
pub(crate) fn boundary_subscriber_declaration(
    names: &SymfonyNames,
    operations: &[PlacedOperation<'_>],
    boot_check: Option<BootCheckSwitches>,
    parent_class: &str,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(names.class_of(ClassRole::Boundary)?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "The boundary of api '{}', which the bundle registers as an event subscriber.",
            names.api_key()
        )),
        vec![Modifier::Final],
    );
    let parent = file.type_name(parent_class);

    declaration.attributes = vec![exclude_attribute(&mut file)];
    declaration.extends = vec![TypeUse::named(&parent)];

    let mut arms = Vec::with_capacity(operations.len() + 1);

    for placed in operations {
        let (constraint, _) = names.input_constraint(placed.operation.id.as_str())?;
        let written = file.name(constraint);

        arms.push(MatchArm {
            condition: Some(exported(placed.operation.id.as_str())),
            value: instance(&written, Vec::new()),
        });
    }

    arms.push(MatchArm {
        condition: None,
        value: Expression::Throw(Box::new(instance(
            LOGIC_EXCEPTION,
            vec![Argument::positional(Expression::Interpolated(vec![
                InterpolatedPart::Text(format!(
                    "seampact: the api '{}' has no operation '",
                    names.api_key()
                )),
                InterpolatedPart::Embedded(Expression::Variable("operationId".to_owned())),
                InterpolatedPart::Text("'.".to_owned()),
            ]))],
        ))),
    });

    let constraint_type = file.type_name(CONSTRAINT_CLASS);
    let contract = class_name_of(&mut file, names.class_of(ClassRole::Contract)?);
    let resolver = file.name(names.class_of(ClassRole::InputResolver)?);
    let attribute = class_name_of(&mut file, names.class_of(ClassRole::OperationAttribute)?);
    let exception = class_name_of(&mut file, names.layout.contract_exception());
    let checks_hooks = boot_check.is_some_and(|switches| switches.hooks);
    let checks_rules = boot_check.is_some() && names.input_rules().is_some();

    declaration.members = class_members(
        Vec::new(),
        vec![
            protected_returning("contractClass", string_type(), contract),
            {
                let mut input_constraint = protected_returning(
                    "inputConstraint",
                    TypeUse::named(&constraint_type),
                    Expression::Match {
                        subject: Box::new(Expression::Variable("operationId".to_owned())),
                        arms,
                    },
                );

                input_constraint.parameters = vec![parameter("operationId", Some(string_type()))];

                input_constraint
            },
            protected_returning(
                "inputAttribute",
                string_type(),
                Expression::StaticMember {
                    class: resolver,
                    name: "INPUT_ATTRIBUTE".to_owned(),
                },
            ),
            protected_returning("operationAttribute", string_type(), attribute),
            protected_returning("contractExceptionClass", string_type(), exception),
            protected_returning(
                "checksHooks",
                TypeUse::named("bool"),
                Expression::Boolean(checks_hooks),
            ),
            protected_returning(
                "checksInputRules",
                TypeUse::named("bool"),
                Expression::Boolean(checks_rules),
            ),
        ],
    );

    Ok((file, declaration))
}

fn protected_returning(
    name: &str,
    returns: TypeUse,
    value: Expression,
) -> seampact_code_model::Method {
    method(
        name,
        Visibility::Protected,
        Vec::new(),
        Vec::new(),
        Some(returns),
        Some(vec![Statement::Return(Some(value))]),
    )
}
