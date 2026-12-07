//! The small expressions the Laravel classes are written from: calls, class constants, array
//! reads, strings as the dumper and as `var_export` write them.

use seampact_code_model::{Argument, Expression, positional};

const CLASS_CONSTANT: &str = "class";

/// A variable.
pub(super) fn variable(name: &str) -> Expression {
    Expression::Variable(name.to_owned())
}

/// A string as Nette's dumper writes it.
pub(super) fn dumped(text: &str) -> Expression {
    Expression::StringLiteral(text.to_owned())
}

/// A string as `var_export` writes it.
pub(super) fn exported(text: &str) -> Expression {
    Expression::ExportedString(text.to_owned())
}

/// `Name::class`.
pub(super) fn class_constant(class: &str) -> Expression {
    static_member(class, CLASS_CONSTANT)
}

/// `Class::name`.
pub(super) fn static_member(class: &str, name: &str) -> Expression {
    Expression::StaticMember {
        class: class.to_owned(),
        name: name.to_owned(),
    }
}

/// `Class::method(arguments)`.
pub(super) fn static_call(class: &str, method: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(static_member(class, method)),
        arguments: positional(arguments),
    }
}

/// `target->method(arguments)`.
pub(super) fn call_on(target: Expression, method: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(target),
            name: method.to_owned(),
        }),
        arguments: positional(arguments),
    }
}

/// `function(arguments)`.
pub(super) fn function_call(function: &str, arguments: Vec<Expression>) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Name(function.to_owned())),
        arguments: positional(arguments),
    }
}

/// `new class(arguments)`.
pub(super) fn instance(class: &str, arguments: Vec<Argument>) -> Expression {
    Expression::New {
        class: class.to_owned(),
        arguments,
    }
}

/// `target['key']`, the key written as `var_export` writes it.
pub(super) fn index_of(target: Expression, key: &str) -> Expression {
    Expression::Index {
        target: Box::new(target),
        index: Box::new(exported(key)),
    }
}

/// `$target->member`.
pub(super) fn member_of(target: Expression, member: &str) -> Expression {
    Expression::Member {
        target: Box::new(target),
        name: member.to_owned(),
    }
}
