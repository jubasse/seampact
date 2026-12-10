//! The small pieces of a Python class the operation types are built from.

use seampact_code_model::{
    Argument, Attribute, Constant, Declaration, DeclarationKind, Expression, Field, Member, Method,
    Modifier, Parameter, Statement, TypeUse,
};

/// A class named `name` with its docstring line, decorators, bases and members.
pub(crate) fn class_declaration(
    name: &str,
    doc: String,
    decorators: Vec<Attribute>,
    bases: Vec<TypeUse>,
    members: Vec<Member>,
) -> Declaration {
    Declaration {
        kind: DeclarationKind::Class,
        name: name.to_owned(),
        doc: vec![doc],
        attributes: decorators,
        visibility: None,
        modifiers: Vec::new(),
        extends: bases,
        implements: Vec::new(),
        permits: Vec::new(),
        members,
    }
}

/// A class named `name` with no docstring, its bases and members.
pub(crate) fn undocumented_class(
    name: &str,
    bases: Vec<TypeUse>,
    members: Vec<Member>,
) -> Declaration {
    Declaration {
        doc: Vec::new(),
        ..class_declaration(name, String::new(), Vec::new(), bases, members)
    }
}

/// An annotated class attribute, `name: type_use`.
pub(crate) fn field(name: &str, type_use: TypeUse, default: Option<Expression>) -> Member {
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
pub(crate) fn constant(name: &str, type_use: Option<TypeUse>, value: Expression) -> Member {
    Member::Constant(Constant {
        name: name.to_owned(),
        doc: Vec::new(),
        visibility: None,
        type_use,
        value,
    })
}

/// A parameter with an optional annotation and no default.
pub(crate) fn parameter(name: &str, type_use: Option<TypeUse>) -> Parameter {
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
pub(crate) fn method(
    name: &str,
    parameters: Vec<Parameter>,
    returns: TypeUse,
    body: Option<Vec<Statement>>,
) -> Method {
    Method {
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        parameters,
        returns: Some(returns),
        throws: Vec::new(),
        default_value: None,
        body,
    }
}

/// A `@classmethod`: no receiver, the class passed as the first parameter `cls`.
pub(crate) fn class_method(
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
pub(crate) fn python_repr(value: &str) -> String {
    let escaped = value.replace('\\', "\\\\");

    if escaped.contains('\'') && !escaped.contains('"') {
        return format!("\"{escaped}\"");
    }

    format!("'{}'", escaped.replace('\'', "\\'"))
}

/// The type `name` applied to `arguments`, such as `list[str]`.
pub(crate) fn generic(name: &str, arguments: Vec<TypeUse>) -> TypeUse {
    TypeUse::Named {
        name: name.to_owned(),
        arguments,
    }
}

/// A call of the function `callee` with positional `arguments`.
pub(crate) fn call(callee: &str, arguments: Vec<Expression>) -> Expression {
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
pub(crate) fn super_call(method: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(call("super", Vec::new())),
            name: method.to_owned(),
        }),
        arguments: arguments.into_iter().map(Argument::positional).collect(),
    }
}
