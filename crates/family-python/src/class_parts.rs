//! The small pieces of a Python class the operation types are built from.

use seampact_code_model::{
    Argument, Attribute, Constant, Declaration, DeclarationKind, Expression, Field, Member, Method,
    Modifier, Parameter, Statement, TypeUse,
};

/// A class named `name` with its docstring line, decorators, bases and members.
#[must_use]
pub fn class_declaration(
    name: &str,
    doc: String,
    decorators: Vec<Attribute>,
    bases: Vec<TypeUse>,
    members: Vec<Member>,
) -> Declaration {
    Declaration {
        doc: vec![doc],
        attributes: decorators,
        extends: bases,
        members,
        ..Declaration::new(DeclarationKind::Class, name)
    }
}

/// A class named `name` with no docstring, its bases and members.
#[must_use]
pub fn undocumented_class(name: &str, bases: Vec<TypeUse>, members: Vec<Member>) -> Declaration {
    Declaration {
        doc: Vec::new(),
        ..class_declaration(name, String::new(), Vec::new(), bases, members)
    }
}

/// An annotated class attribute, `name: type_use`.
#[must_use]
pub fn field(name: &str, type_use: TypeUse, default: Option<Expression>) -> Member {
    Member::Field(Field {
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        type_use: Some(type_use),
        default,
    })
}

/// A class attribute assigned once, `name = value`, or `name: type_use = value`.
#[must_use]
pub fn constant(name: &str, type_use: Option<TypeUse>, value: Expression) -> Member {
    Member::Constant(Constant {
        name: name.to_owned(),
        doc: Vec::new(),
        visibility: None,
        type_use,
        value,
    })
}

/// A parameter with an optional annotation and no default.
#[must_use]
pub fn parameter(name: &str, type_use: Option<TypeUse>) -> Parameter {
    Parameter {
        name: name.to_owned(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        type_use,
        default: None,
    }
}

/// A method; a `None` body is an abstract one, written `: ...`.
#[must_use]
pub fn method(
    name: &str,
    parameters: Vec<Parameter>,
    returns: TypeUse,
    body: Option<Vec<Statement>>,
) -> Method {
    Method {
        parameters,
        returns: Some(returns),
        body,
        ..Method::new(name)
    }
}

/// A `@classmethod`: no receiver, the class passed as the first parameter `cls`.
#[must_use]
pub fn class_method(
    name: &str,
    parameters: Vec<Parameter>,
    returns: TypeUse,
    body: Vec<Statement>,
) -> Method {
    let mut written = method(name, parameters, returns, Some(body));

    written.attributes = vec![Attribute {
        name: "classmethod".to_owned(),
        arguments: Vec::new(),
    }];
    written.modifiers = vec![Modifier::Static];

    written
}

/// `value` as Python's `repr` writes a string, for the text of a message.
#[must_use]
pub fn python_repr(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\");

    if escaped.contains('\'') && !escaped.contains('"') {
        return format!("\"{escaped}\"");
    }

    format!("'{}'", escaped.replace('\'', "\\'"))
}

/// The type `name` applied to `arguments`, such as `list[str]`.
#[must_use]
pub fn generic(name: &str, arguments: Vec<TypeUse>) -> TypeUse {
    TypeUse::Named {
        name: name.to_owned(),
        arguments,
    }
}

/// A call of the function `callee` with positional `arguments`.
#[must_use]
pub fn call(callee: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Name(callee.to_owned())),
        arguments: arguments.into_iter().map(Argument::positional).collect(),
    }
}

/// A call of the function `callee` with `arguments`, named or not.
pub(crate) fn call_with(callee: &str, arguments: Vec<Argument>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Name(callee.to_owned())),
        arguments,
    }
}

/// `super().method(arguments)`.
#[must_use]
pub fn super_call(method: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(call("super", Vec::new())),
            name: method.to_owned(),
        }),
        arguments: arguments.into_iter().map(Argument::positional).collect(),
    }
}
