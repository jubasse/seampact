//! A statement of a method body.

use crate::tree::Expression;

/// A statement; the printer writes the language's terminator and block syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// An expression evaluated for its effect.
    Expression(Expression),
    /// A return, with its value when it has one.
    Return(Option<Expression>),
    /// An assignment.
    Assign {
        /// What is assigned.
        target: Expression,
        /// The value.
        value: Expression,
    },
    /// A conditional; an empty `otherwise` writes no `else`.
    If {
        /// The condition.
        condition: Expression,
        /// The statements run when it holds.
        then: Vec<Statement>,
        /// The statements run when it does not.
        otherwise: Vec<Statement>,
    },
    /// A thrown exception: `throw` or `raise`.
    Throw(Expression),
    /// A blank line where the 1.x output has one.
    BlankLine,
}
