//! An expression of a statement, an argument or an initializer.

/// An expression; the printer writes each form in the language's own syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    /// A constant, function or class name as written (`self::CODE` is a static member instead).
    Name(String),
    /// A local variable or a parameter: `$name` in PHP, `name` elsewhere.
    Variable(String),
    /// The current instance: `$this`, `self` or `this`.
    This,
    /// A string literal, escaped for the language.
    StringLiteral(String),
    /// An integer literal.
    Integer(i64),
    /// A boolean literal.
    Boolean(bool),
    /// The null literal: `null` or `None`.
    Null,
    /// An instance member: `$a->b`, `a.b`.
    Member {
        /// The instance.
        target: Box<Expression>,
        /// The member's name.
        name: String,
    },
    /// A static member or a constant of a class: `A::B`, `A.B`.
    StaticMember {
        /// The class as written.
        class: String,
        /// The member's name.
        name: String,
    },
    /// A call.
    Call {
        /// The called function or method.
        callee: Box<Expression>,
        /// The arguments.
        arguments: Vec<Argument>,
    },
    /// An instance creation: `new A(...)` in PHP and Java, `A(...)` in Python.
    New {
        /// The class as written.
        class: String,
        /// The constructor's arguments.
        arguments: Vec<Argument>,
    },
    /// The null test of the language: `$x === null`, `x is None`, `x == null`.
    IsNull(Box<Expression>),
    /// The non-null test of the language: `$x !== null`, `x is not None`, `x != null`.
    IsNotNull(Box<Expression>),
    /// A negation: `!x` or `not x`.
    Not(Box<Expression>),
    /// A binary operation; a binary operand is printed in parentheses.
    Binary {
        /// The left operand.
        left: Box<Expression>,
        /// The operator.
        operator: BinaryOperator,
        /// The right operand.
        right: Box<Expression>,
    },
    /// A list literal: `[a, b]` in PHP and Python, `List.of(a, b)` in Java.
    List(Vec<Expression>),
    /// A keyed list, one entry per line: `['a' => 1]` in PHP, `{"a": 1}` in Python,
    /// `Map.of("a", 1)` in Java.
    Map(Vec<(Expression, Expression)>),
    /// A choice between two values: `c ? a : b`, `a if c else b`.
    Conditional {
        /// The condition.
        condition: Box<Expression>,
        /// The value when it holds.
        then: Box<Expression>,
        /// The value when it does not.
        otherwise: Box<Expression>,
    },
}

/// An argument of a call, a creation or an attribute; named when `name` is present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    /// The parameter's name for a named argument: `name: v`, `name=v`, `name = v`.
    pub name: Option<String>,
    /// The value.
    pub value: Expression,
}

impl Argument {
    /// A positional argument.
    #[must_use]
    pub fn positional(value: Expression) -> Self {
        Self { name: None, value }
    }
}

/// The binary operators of the model, written by the language's rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    /// Logical and.
    And,
    /// Logical or.
    Or,
    /// Value equality: `===` in PHP, `==` elsewhere.
    Equal,
    /// Value inequality: `!==` in PHP, `!=` elsewhere.
    NotEqual,
}
