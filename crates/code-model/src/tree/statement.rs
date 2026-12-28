//! A statement of a method body.

use crate::tree::{Expression, TypeUse};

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
    /// A one-line doc comment before a statement, such as PHP's `/** @var T $x */`; a line
    /// comment in a language whose docs are docstrings.
    DocComment(String),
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
    /// A name bound to a value under a declared type, `NAME: T = value` (Python).
    Declare {
        /// The name, written as given.
        name: String,
        /// The declared type.
        type_use: TypeUse,
        /// The value.
        value: Expression,
    },
    /// A name for a union of types, `type Name = A | B` (Python).
    TypeAlias {
        /// The alias.
        name: String,
        /// The alternatives, in order.
        alternatives: Vec<TypeUse>,
    },
    /// A value yielded by a generator, a tuple when there are several: `yield a, b` (Python).
    Yield(Vec<Expression>),
    /// A loop over an iterable, `for binding in iterable:` (Python).
    ForIn {
        /// The names the items are bound to, written as given (`name, value`).
        binding: String,
        /// What is iterated.
        iterable: Expression,
        /// The statements run for each item.
        body: Vec<Statement>,
    },
}
