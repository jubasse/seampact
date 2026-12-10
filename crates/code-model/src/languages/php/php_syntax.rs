//! The small expressions the PHP targets' classes are written from: calls, class constants,
//! array reads, strings as the dumper and as `var_export` write them.

use crate::expression_builders::static_member;
use crate::tree::Expression;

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

/// `target['key']`, the key written as `var_export` writes it.
#[must_use]
pub fn index_of(target: Expression, key: &str) -> Expression {
    Expression::Index {
        target: Box::new(target),
        index: Box::new(exported(key)),
    }
}
