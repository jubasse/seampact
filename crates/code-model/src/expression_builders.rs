//! The small expressions every language's builders are written from: member reads, calls,
//! instance creations and named arguments.

use crate::api_declarations::declaration_parts::positional;
use crate::tree::{Argument, Expression};

/// `Class::name`.
#[must_use]
pub fn static_member(class: &str, name: &str) -> Expression {
    Expression::StaticMember {
        class: class.to_owned(),
        name: name.to_owned(),
    }
}

/// `Class::method(arguments)`.
#[must_use]
pub fn static_call(class: &str, method: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(static_member(class, method)),
        arguments: positional(arguments),
    }
}

/// `target.method(arguments)`.
#[must_use]
pub fn call_on(target: Expression, method: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(target),
            name: method.to_owned(),
        }),
        arguments: positional(arguments),
    }
}

/// `function(arguments)`.
#[must_use]
pub fn function_call(function: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Name(function.to_owned())),
        arguments: positional(arguments),
    }
}

/// `new class(arguments)`.
#[must_use]
pub fn instance(class: &str, arguments: Vec<Argument>) -> Expression {
    Expression::New {
        class: class.to_owned(),
        arguments,
    }
}

/// `target.member`.
#[must_use]
pub fn member_of(target: Expression, member: &str) -> Expression {
    Expression::Member {
        target: Box::new(target),
        name: member.to_owned(),
    }
}

/// The named argument `name: value`.
#[must_use]
pub fn named_argument(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}
