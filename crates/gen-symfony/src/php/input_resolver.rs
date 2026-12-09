//! The api's input value resolver, tagged `controller.argument_value_resolver` at priority 150
//! (`InputResolverFile.php`): for a parameter typed with one of the api's input classes it
//! returns the checked input the boundary stored in the request, and nothing else. A request
//! that never passed the boundary has none stored, which is refused.

use seampact_code_model::{
    Argument, Declaration, Expression, InterpolatedPart, LogicalOperator, Modifier, PHP,
    PhpClassFile, Statement, TypeUse, Visibility, call_on, class_declaration, class_members,
    doc_lines, function_call, instance, member_of, method, parameter, public_constant,
    self_constant, variable,
};
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::{PlacedOperation, SymfonyNames};
use crate::php::syntax::{class_name_of, exclude_attribute, private_constant};

const REQUEST_CLASS: &str = "Symfony\\Component\\HttpFoundation\\Request";
const ARGUMENT_CLASS: &str = "Symfony\\Component\\HttpKernel\\ControllerMetadata\\ArgumentMetadata";
const RESOLVER_INTERFACE: &str =
    "Symfony\\Component\\HttpKernel\\Controller\\ValueResolverInterface";
const BYPASSED_EXCEPTION: &str = "ContractBypassedException";
const PRIORITY: i64 = 150;
const BYPASSED_TAIL: &str = ", but no checked input of that operation is stored: the request did not pass the boundary, as a sub-request from forward() or a direct call does.";

/// The input resolver class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a runtime class the runtime lacks.
pub(crate) fn input_resolver_declaration(
    names: &SymfonyNames,
    operations: &[PlacedOperation<'_>],
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(&PHP, names.class_of(ClassRole::InputResolver)?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines("Hands each contract handler the input the boundary checked for its operation."),
        vec![Modifier::Final],
    );

    declaration.attributes = vec![exclude_attribute(&mut file)];
    declaration.implements = vec![TypeUse::named(&file.type_name(RESOLVER_INTERFACE))];

    let mut inputs = Vec::with_capacity(operations.len());

    for placed in operations {
        if let Some(operation_names) = names.layout.operation(placed.operation.id.as_str()) {
            inputs.push(class_name_of(&mut file, &operation_names.input));
        }
    }

    let request = file.type_name(REQUEST_CLASS);
    let argument = file.type_name(ARGUMENT_CLASS);
    let bypassed = file.name(&names.runtime(BYPASSED_EXCEPTION)?);
    let resolve_parameters = vec![
        parameter("request", Some(TypeUse::named(&request))),
        parameter("argument", Some(TypeUse::named(&argument))),
    ];

    let constants = vec![
        public_constant(
            "INPUT_ATTRIBUTE",
            Vec::new(),
            Expression::StringLiteral(format!("_seampact_{}_input", names.api_key())),
        ),
        public_constant("PRIORITY", Vec::new(), Expression::Integer(PRIORITY)),
        private_constant("INPUT_CLASSES", "", Expression::List(inputs)),
    ];

    declaration.members = class_members(
        constants,
        vec![method(
            "resolve",
            Visibility::Public,
            doc_lines("@return list<object>"),
            resolve_parameters,
            Some(TypeUse::named("iterable")),
            Some(resolve_body(&bypassed)),
        )],
    );

    Ok((file, declaration))
}

fn resolve_body(bypassed: &str) -> Vec<Statement> {
    let type_variable = variable("type");
    let input_variable = variable("input");

    vec![
        Statement::Assign {
            target: type_variable.clone(),
            value: call_on(variable("argument"), "getType", Vec::new()),
        },
        Statement::If {
            condition: Expression::Logical {
                operator: LogicalOperator::Or,
                operands: vec![
                    Expression::IsNull(Box::new(type_variable.clone())),
                    Expression::Not(Box::new(function_call(
                        "in_array",
                        vec![
                            type_variable.clone(),
                            self_constant("INPUT_CLASSES"),
                            Expression::Boolean(true),
                        ],
                    ))),
                ],
            },
            then: vec![Statement::Return(Some(Expression::List(Vec::new())))],
            otherwise: Vec::new(),
        },
        Statement::BlankLine,
        Statement::Assign {
            target: input_variable.clone(),
            value: call_on(
                member_of(variable("request"), "attributes"),
                "get",
                vec![self_constant("INPUT_ATTRIBUTE")],
            ),
        },
        Statement::If {
            condition: Expression::Not(Box::new(Expression::InstanceOf {
                value: Box::new(input_variable.clone()),
                class: "$type".to_owned(),
            })),
            then: vec![Statement::Throw(instance(
                bypassed,
                vec![Argument::positional(Expression::Interpolated(vec![
                    InterpolatedPart::Text("The handler parameter '".to_owned()),
                    InterpolatedPart::Embedded(call_on(
                        variable("argument"),
                        "getName",
                        Vec::new(),
                    )),
                    InterpolatedPart::Text("' takes the contract input ".to_owned()),
                    InterpolatedPart::Embedded(type_variable),
                    InterpolatedPart::Text(BYPASSED_TAIL.to_owned()),
                ]))],
            ))],
            otherwise: Vec::new(),
        },
        Statement::BlankLine,
        Statement::Return(Some(Expression::List(vec![input_variable]))),
    ]
}
