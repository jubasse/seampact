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
    /// A line comment.
    Comment(String),
    /// A loop over the values of a collection (PHP's `foreach`).
    ForEach {
        /// The collection.
        collection: Expression,
        /// The variable each value is bound to, without its sigil.
        value: String,
        /// The statements run for each value.
        body: Vec<Statement>,
    },
    /// A loop over the keys and values of a collection (PHP's `foreach ($a as $k => $v)`).
    ForEachEntry {
        /// The collection.
        collection: Expression,
        /// The variable each key is bound to, without its sigil.
        key: String,
        /// The variable each value is bound to, without its sigil.
        value: String,
        /// The statements run for each entry.
        body: Vec<Statement>,
    },
    /// A loop's next round: `continue;`.
    Continue,
}
