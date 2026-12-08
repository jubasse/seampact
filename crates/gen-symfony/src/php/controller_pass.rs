//! The compiler pass that points each endpoints interface at the one service implementing it, a
//! controller the routes name by the interface (`BundleFiles.php`, `controllerPass`); an
//! interface that no service, or several, implement is left to the boot check, which refuses it.

use indexmap::IndexSet;
use seampact_code_model::{
    BinaryOperator, Declaration, Expression, LogicalOperator, Modifier, PhpClassFile, Statement,
    TypeUse, Visibility, call_on, class_declaration, class_members, doc_lines, dumped,
    function_call, method, parameter, public_constant, self_constant, variable,
};
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::{PlacedOperation, SymfonyNames};
use crate::php::syntax::{class_name_of, private_constant};

const PASS_INTERFACE: &str =
    "Symfony\\Component\\DependencyInjection\\Compiler\\CompilerPassInterface";
const CONTAINER_BUILDER: &str = "Symfony\\Component\\DependencyInjection\\ContainerBuilder";
const PASS_DOC: &str = "Points each endpoints interface at the one service implementing it, a controller the routes name by\nthe interface; an interface that no service, or several, implement is left to the boot check, which refuses it.";
const PRIORITY_DOC: &str = "Before Symfony's controller argument pass (priority 0), which reads the `controller.service_arguments` tag.";
const PRIORITY: i64 = 1;
const CONTROLLER_TAG: &str = "controller.service_arguments";

/// The controller pass class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation with no names.
pub(crate) fn controller_pass_declaration(
    names: &SymfonyNames,
    operations: &[PlacedOperation<'_>],
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let mut file = PhpClassFile::new(names.class_of(ClassRole::ControllerPass)?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(PASS_DOC),
        vec![Modifier::Final],
    );

    declaration.implements = vec![TypeUse::named(&file.type_name(PASS_INTERFACE))];

    let mut endpoints: IndexSet<&str> = IndexSet::new();

    for placed in operations {
        if let Some(operation_names) = names.layout.operation(placed.operation.id.as_str()) {
            endpoints.insert(&operation_names.endpoints);
        }
    }

    let listed = endpoints
        .into_iter()
        .map(|interface| class_name_of(&mut file, interface))
        .collect();
    let container_type = file.type_name(CONTAINER_BUILDER);

    declaration.members = class_members(
        vec![
            public_constant(
                "PRIORITY",
                doc_lines(PRIORITY_DOC),
                Expression::Integer(PRIORITY),
            ),
            private_constant("ENDPOINTS", "", Expression::List(listed)),
        ],
        vec![method(
            "process",
            Visibility::Public,
            Vec::new(),
            vec![parameter(
                "container",
                Some(TypeUse::named(&container_type)),
            )],
            Some(TypeUse::named("void")),
            Some(process_body()),
        )],
    );

    Ok((file, declaration))
}

fn process_body() -> Vec<Statement> {
    let container = variable("container");
    let implementing = variable("implementing");
    let interface = variable("interface");
    let reflection = variable("reflection");
    let class = variable("class");
    let scan = vec![
        Statement::If {
            condition: call_on(variable("definition"), "isAbstract", Vec::new()),
            then: vec![Statement::Continue],
            otherwise: Vec::new(),
        },
        Statement::BlankLine,
        Statement::Assign {
            target: class.clone(),
            value: call_on(
                call_on(container.clone(), "getParameterBag", Vec::new()),
                "resolveValue",
                vec![Expression::Coalesce {
                    value: Box::new(call_on(variable("definition"), "getClass", Vec::new())),
                    fallback: Box::new(variable("id")),
                }],
            ),
        },
        Statement::Assign {
            target: reflection.clone(),
            value: Expression::Conditional {
                condition: Box::new(function_call("is_string", vec![class.clone()])),
                then: Box::new(call_on(
                    container.clone(),
                    "getReflectionClass",
                    vec![class, Expression::Boolean(false)],
                )),
                otherwise: Box::new(Expression::Null),
            },
        },
        Statement::If {
            condition: Expression::Logical {
                operator: LogicalOperator::And,
                operands: vec![
                    Expression::IsNotNull(Box::new(reflection.clone())),
                    call_on(reflection, "implementsInterface", vec![interface.clone()]),
                ],
            },
            then: vec![Statement::Assign {
                target: Expression::Append(Box::new(implementing.clone())),
                value: variable("id"),
            }],
            otherwise: Vec::new(),
        },
    ];
    let first = Expression::Index {
        target: Box::new(implementing.clone()),
        index: Box::new(Expression::Integer(0)),
    };

    vec![Statement::ForEach {
        collection: self_constant("ENDPOINTS"),
        value: "interface".to_owned(),
        body: vec![
            Statement::Assign {
                target: implementing.clone(),
                value: Expression::List(Vec::new()),
            },
            Statement::ForEachEntry {
                collection: call_on(container.clone(), "getDefinitions", Vec::new()),
                key: "id".to_owned(),
                value: "definition".to_owned(),
                body: scan,
            },
            Statement::BlankLine,
            Statement::If {
                condition: Expression::Binary {
                    left: Box::new(function_call("count", vec![implementing])),
                    operator: BinaryOperator::NotEqual,
                    right: Box::new(Expression::Integer(1)),
                },
                then: vec![Statement::Continue],
                otherwise: Vec::new(),
            },
            Statement::BlankLine,
            Statement::Expression(call_on(
                call_on(container.clone(), "getDefinition", vec![first.clone()]),
                "addTag",
                vec![dumped(CONTROLLER_TAG)],
            )),
            Statement::Expression(call_on(
                call_on(container, "setAlias", vec![interface, first]),
                "setPublic",
                vec![Expression::Boolean(true)],
            )),
        ],
    }]
}
