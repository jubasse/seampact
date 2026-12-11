//! The parts every Pydantic target's placement module writes alike: the credentials types of its
//! placement, the api's unexpected-error listener protocol, a tuple of strings, and each
//! operation's `add_operation` call with the generated types it hands the runtime.

use indexmap::IndexMap;
use seampact_code_model::{Argument, CallSplit, Declaration, Expression, Statement, TypeUse};
use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

use crate::class_parts::class_declaration;
use crate::credentials_classes::CredentialsNames;
use crate::module_imports::TYPING_ALIAS;
use crate::operation_layout::OperationTypesLayout;

const CREDENTIALS_ARGUMENT: &str = "credentials";
const CREDENTIALS_TYPE: &str = "CredentialsType";
const LISTENER_BASE: &str = "UnexpectedErrorListener";
const PROTOCOL_BASE: &str = "Protocol";
const ADD_OPERATION: &str = "add_operation";
const OPERATION_TYPES: &str = "OperationTypes";

/// A tuple of string literals, `("a", "b")`, `("a",)` for one.
#[must_use]
pub fn tuple_literal(items: &[&str]) -> Expression {
    Expression::Tuple(
        items
            .iter()
            .map(|item| Expression::StringLiteral((*item).to_owned()))
            .collect(),
    )
}

/// The placement's `credentials=` argument: each identity's credentials class and its attribute
/// per scheme, one identity per line.
#[must_use]
pub fn credentials_types(runtime: &str, layout: &OperationTypesLayout) -> Argument {
    Argument {
        name: Some(CREDENTIALS_ARGUMENT.to_owned()),
        value: credentials_dictionary(runtime, "", &layout.credentials),
    }
}

/// The dictionary of each identity's `CredentialsType`, one identity per line; `class_prefix` is
/// written before each credentials class (the alias of its module, with its dot).
#[must_use]
pub fn credentials_dictionary(
    runtime: &str,
    class_prefix: &str,
    credentials_by_identity: &IndexMap<String, CredentialsNames>,
) -> Expression {
    let entries = credentials_by_identity
        .iter()
        .map(|(identity, credentials)| {
            let attributes = credentials
                .attributes
                .iter()
                .map(|(scheme, attribute)| {
                    (
                        Expression::StringLiteral(scheme.clone()),
                        Expression::StringLiteral(attribute.clone()),
                    )
                })
                .collect();

            (
                Expression::StringLiteral(identity.clone()),
                Expression::SplitCall {
                    callee: Box::new(Expression::Name(format!("{runtime}.{CREDENTIALS_TYPE}"))),
                    arguments: vec![
                        Argument::positional(Expression::Name(format!(
                            "{class_prefix}{}",
                            credentials.class_name
                        ))),
                        Argument::positional(Expression::Map(attributes)),
                    ],
                    split: CallSplit::HugOrExplode,
                },
            )
        })
        .collect();

    Expression::DictionaryOnePerLine(entries)
}

/// The api's unexpected-error listener protocol, a subclass of the hooks' own.
#[must_use]
pub fn unexpected_error_listener(
    api: &str,
    hooks: &str,
    layout: &OperationTypesLayout,
) -> Declaration {
    class_declaration(
        &layout.unexpected_error_listener,
        format!("Hears of each failure api '{api}' answers with its 500."),
        Vec::new(),
        vec![
            TypeUse::named(&format!("{hooks}.{LISTENER_BASE}")),
            TypeUse::named(&format!("{TYPING_ALIAS}.{PROTOCOL_BASE}")),
        ],
        Vec::new(),
    )
}

/// The arguments of one operation's `OperationTypes`; `proofs_model` is the qualified
/// `<Op>Proofs` class.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout names no types for `operation_id`.
pub fn operation_types_arguments(
    layout: &OperationTypesLayout,
    operation_id: &str,
    proofs_model: Option<&str>,
) -> Result<Vec<Argument>, TargetFailure> {
    let names = layout.operations.get(operation_id).ok_or_else(|| {
        InternalError::new(format!(
            "the layout names no types for operation '{operation_id}'"
        ))
    })?;
    let mut responses: Vec<(&i64, &String)> = names.responses.iter().collect();

    responses.sort_by_key(|(status, _)| **status);

    let responses = responses
        .into_iter()
        .map(|(status, name)| {
            Expression::Tuple(vec![
                Expression::Integer(*status),
                Expression::Name(name.clone()),
            ])
        })
        .collect();
    let mut arguments = vec![
        named_argument("request", Expression::Name(names.request.clone())),
        named_argument("responses", Expression::Tuple(responses)),
        named_argument("errors", Expression::Name(names.errors.clone())),
    ];

    if let Some(proofs_model) = proofs_model {
        arguments.push(named_argument(
            "proofs",
            Expression::Name(proofs_model.to_owned()),
        ));
    }

    Ok(arguments)
}

/// One `add_operation` call in `bind_<api>()`, split as ruff splits it: on one line when it
/// fits, else one argument per line, the operation's `OperationTypes` a nested call split the
/// same way.
#[must_use]
pub fn add_operation_call(
    runtime: &str,
    mut arguments: Vec<Argument>,
    types: Vec<Argument>,
) -> Statement {
    arguments.push(Argument::positional(Expression::SplitCall {
        callee: Box::new(Expression::Name(format!("{runtime}.{OPERATION_TYPES}"))),
        arguments: types,
        split: CallSplit::HugOrExplode,
    }));

    Statement::Expression(Expression::SplitCall {
        callee: Box::new(Expression::Name(format!("{runtime}.{ADD_OPERATION}"))),
        arguments,
        split: CallSplit::Explode,
    })
}

fn named_argument(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}
