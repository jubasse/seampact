//! The parts the placement module of every Python target writes alike: the version stamp, the
//! handler factories class, the hook factory parameters of `bind_<api>()` and the registration of
//! one operation.

use seampact_code_model::{
    Argument, CallSplit, Declaration, Expression, Member, Parameter, Statement, TypeUse,
};
use seampact_target::TargetFailure;

use crate::class_parts::{class_declaration, field, parameter};
use crate::declaration_idioms::frozen_keyword_dataclass;
use crate::module_imports::{ABC_ALIAS, HOOKS_ALIAS, TYPING_ALIAS};
use crate::operation_layout::OperationTypesLayout;
use crate::placement_lines::{add_operation_call, operation_types_arguments};

/// The name the placement module binds the version stamp to.
pub const GENERATED_BY_NAME: &str = "GENERATED_BY";

/// The name the placement module binds the api's placement to.
pub const PLACEMENT_NAME: &str = "PLACEMENT";

/// The bare `*` parameter that makes the parameters after it keyword-only.
const KEYWORD_ONLY_MARKER: &str = "*";

/// `GENERATED_BY: _typing.Final = "<version>"`.
#[must_use]
pub fn generated_by_statement(version: &str) -> Statement {
    typing_final_declaration(GENERATED_BY_NAME, text_expression(version))
}

/// `<name>: _typing.Final = <value>`.
#[must_use]
pub fn typing_final_declaration(name: &str, value: Expression) -> Statement {
    Statement::Declare {
        name: name.to_owned(),
        type_use: TypeUse::named(&format!("{TYPING_ALIAS}.Final")),
        value,
    }
}

/// A string literal.
#[must_use]
pub fn text_expression(value: &str) -> Expression {
    Expression::StringLiteral(value.to_owned())
}

/// A name.
#[must_use]
pub fn name_expression(name: &str) -> Expression {
    Expression::Name(name.to_owned())
}

/// A named argument.
#[must_use]
pub fn named_argument(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

/// `name or {}`.
#[must_use]
pub fn or_empty_mapping(name: &str) -> Expression {
    Expression::Name(format!("{name} or {{}}"))
}

/// The member `member` of the runtime module imported as `runtime`.
#[must_use]
pub fn runtime_name(runtime: &str, member: &str) -> Expression {
    Expression::Name(format!("{runtime}.{member}"))
}

/// A call of the runtime's `callee` that hugs its arguments on one line when they fit, else puts
/// one per line.
#[must_use]
pub fn runtime_call(runtime: &str, callee: &str, arguments: Vec<Argument>) -> Expression {
    Expression::SplitCall {
        callee: Box::new(runtime_name(runtime, callee)),
        arguments,
        split: CallSplit::HugOrExplode,
    }
}

/// The type `<runtime>.Factory[produced]`.
#[must_use]
pub fn factory_of(runtime: &str, produced: TypeUse) -> TypeUse {
    TypeUse::Named {
        name: format!("{runtime}.Factory"),
        arguments: vec![produced],
    }
}

/// A parameter annotated `type_use`, with no default.
#[must_use]
pub fn typed_parameter(name: &str, type_use: TypeUse) -> Parameter {
    parameter(name, Some(type_use))
}

/// A parameter annotated `type_use | None`, defaulting to `None`.
#[must_use]
pub fn optional_parameter(name: &str, type_use: TypeUse) -> Parameter {
    Parameter {
        default: Some(Expression::Null),
        ..typed_parameter(name, TypeUse::Nullable(Box::new(type_use)))
    }
}

/// The `*` that makes the parameters after it keyword-only.
#[must_use]
pub fn keyword_only_marker() -> Parameter {
    parameter(KEYWORD_ONLY_MARKER, None)
}

/// An optional parameter holding a mapping from id to the factory of the hook `hook`.
#[must_use]
pub fn hook_factories_parameter(runtime: &str, name: &str, hook: &str) -> Parameter {
    let mapping = TypeUse::Named {
        name: format!("{ABC_ALIAS}.Mapping"),
        arguments: vec![
            TypeUse::named("str"),
            factory_of(runtime, TypeUse::named(&format!("{HOOKS_ALIAS}.{hook}"))),
        ],
    };

    optional_parameter(name, mapping)
}

/// The dataclass of the handler factories: one optional factory per endpoints protocol.
#[must_use]
pub fn handler_factories_declaration(
    layout: &OperationTypesLayout,
    runtime: &str,
    doc: &str,
) -> Declaration {
    let members: Vec<Member> = layout
        .endpoints_owners()
        .into_iter()
        .map(|(endpoints, attribute)| {
            field(
                attribute,
                TypeUse::Nullable(Box::new(factory_of(runtime, TypeUse::named(endpoints)))),
                None,
            )
        })
        .collect();

    class_declaration(
        &layout.handler_factories,
        doc.to_owned(),
        vec![frozen_keyword_dataclass()],
        Vec::new(),
        members,
    )
}

/// One `add_operation` call of `bind_<api>()`: `binding`, the operation's id, `middle_arguments`
/// (the target's own), `handlers.<owner>` and the call function, then the operation's types.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the layout names no types for `operation_id`.
pub fn operation_registration(
    runtime: &str,
    layout: &OperationTypesLayout,
    operation_id: &str,
    proofs_model: Option<&str>,
    middle_arguments: Vec<Expression>,
    call_function: &str,
) -> Result<Statement, TargetFailure> {
    let owner = layout
        .operations
        .get(operation_id)
        .map(|names| names.owner_attribute.as_str())
        .ok_or_else(|| {
            seampact_diagnostics::InternalError::new(format!(
                "the layout names no types for operation '{operation_id}'"
            ))
        })?;
    let types = operation_types_arguments(layout, operation_id, proofs_model)?;
    let mut arguments = vec![
        Argument::positional(name_expression("binding")),
        Argument::positional(text_expression(operation_id)),
    ];

    arguments.extend(middle_arguments.into_iter().map(Argument::positional));
    arguments.push(Argument::positional(name_expression(&format!(
        "handlers.{owner}"
    ))));
    arguments.push(Argument::positional(name_expression(call_function)));

    Ok(add_operation_call(runtime, arguments, types))
}
