//! The small expressions the PHP targets' classes are written from: calls, class constants,
//! array reads, strings as the dumper and as `var_export` write them.

use crate::api_declarations::declaration_parts::positional;
use crate::tree::{Argument, Expression};

const CLASS_CONSTANT: &str = "class";

/// A variable.
#[must_use]
pub fn variable(name: &str) -> Expression {
    Expression::Variable(name.to_owned())
}

/// A string as Nette's dumper writes it.
#[must_use]
pub fn dumped(text: &str) -> Expression {
    Expression::StringLiteral(text.to_owned())
}

/// A string as `var_export` writes it.
#[must_use]
pub fn exported(text: &str) -> Expression {
    Expression::ExportedString(text.to_owned())
}

/// `Name::class`.
#[must_use]
pub fn class_constant(class: &str) -> Expression {
    static_member(class, CLASS_CONSTANT)
}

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

/// `target->method(arguments)`.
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

/// `target['key']`, the key written as `var_export` writes it.
#[must_use]
pub fn index_of(target: Expression, key: &str) -> Expression {
    Expression::Index {
        target: Box::new(target),
        index: Box::new(exported(key)),
    }
}

/// `$target->member`.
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
