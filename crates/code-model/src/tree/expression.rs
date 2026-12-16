//! An expression of a statement, an argument or an initializer.

use seampact_json::JsonValue;

use crate::tree::{Attribute, Modifier, Parameter, Statement, TypeUse};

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
    /// A JSON value written as a Python literal in ruff's layout: a non-empty object or array
    /// one item per line with a trailing comma, a long string cut into parenthesised parts.
    Data(JsonValue),
    /// A dictionary with one entry per line and a trailing comma: `{"a": B, "c": D}` laid out
    /// as ruff keeps a dictionary with a magic trailing comma (Python).
    DictionaryOnePerLine(Vec<(Expression, Expression)>),
    /// A Python set display, `{a, b}`.
    Set(Vec<Expression>),
    /// A membership test, `item in collection` (Python).
    Contains {
        /// The tested value.
        item: Box<Expression>,
        /// What it is looked up in.
        collection: Box<Expression>,
    },
    /// A Python tuple: `(a, b)`, `(a,)` for one item, `()` for none.
    Tuple(Vec<Expression>),
    /// A Python tuple with one item per line and a trailing comma, as ruff keeps one with a
    /// magic trailing comma; `()` for none. Laid out where a class attribute, a declaration or an
    /// assignment holds it; elsewhere it is written as a [`Expression::Tuple`].
    TupleOnePerLine(Vec<Expression>),
    /// A Python list with one item per line and a trailing comma, laid out as
    /// [`Expression::TupleOnePerLine`] is; `[]` for none.
    ListOnePerLine(Vec<Expression>),
    /// A Python `await` of a call.
    Await(Box<Expression>),
    /// A call that Python's formatter splits over lines when it does not fit one (Python).
    SplitCall {
        /// What is called.
        callee: Box<Expression>,
        /// The arguments, each on one line unless it is itself a split call or a dictionary.
        arguments: Vec<Argument>,
        /// How the call splits.
        split: CallSplit,
    },
    /// A number written as given, in every language: a float (`1.5`, `1.0E+25`) or a Java `long`
    /// (`1L`).
    Number(String),
    // The forms below are PHP's: no other language builds them, and a printer under another
    // language's rules writes them the PHP way.
    /// A string as PHP's `var_export` writes it: single quotes, `\\` and `\'` escaped, nothing
    /// else, where [`Expression::StringLiteral`] writes it as Nette's dumper does.
    ExportedString(String),
    /// An element of an array: `$a['k']`.
    Index {
        /// The array.
        target: Box<Expression>,
        /// The key.
        index: Box<Expression>,
    },
    /// An array or argument unpacked in place: `...$a`.
    Spread(Box<Expression>),
    /// An expression in parentheses: `($a ?? false)`.
    Parenthesized(Box<Expression>),
    /// The value, or the fallback when it is null or unset: `$a ?? $b`.
    Coalesce {
        /// The value.
        value: Box<Expression>,
        /// What stands when the value is null or unset.
        fallback: Box<Expression>,
    },
    /// A method used as a function value: `operationIds::contains` in Java.
    MethodReference {
        /// What the method belongs to.
        target: Box<Expression>,
        /// The method's name.
        name: String,
    },
    /// Strings joined: `$a . 'b' . self::C`.
    Concat(Vec<Expression>),
    /// A type test: `$a instanceof B`.
    InstanceOf {
        /// The tested value.
        value: Box<Expression>,
        /// The class as written.
        class: String,
    },
    /// A throw used as a value: `$a ?: throw new E()`.
    Throw(Box<Expression>),
    /// A PHP array, written as Nette's dumper or one entry per line.
    Array {
        /// How the array is laid out.
        layout: ArrayLayout,
        /// The entries, in order.
        entries: Vec<ArrayEntry>,
    },
    /// A PHP closure: `static fn (array $a): bool => $a !== []`, `function () { ... }`.
    Closure(Box<Closure>),
    /// A double-quoted PHP string with embedded expressions: `"a {$b} c"`.
    Interpolated(Vec<InterpolatedPart>),
    /// Operands joined by one logical operator, none parenthesised: `$a && !$b || $c`.
    Logical {
        /// The operator between every two operands.
        operator: LogicalOperator,
        /// The operands, in order.
        operands: Vec<Expression>,
    },
    /// A PHP `match`: `match ($a) { 'x' => 1, default => 2 }`.
    Match {
        /// The matched value.
        subject: Box<Expression>,
        /// The arms, in order.
        arms: Vec<MatchArm>,
    },
    /// An element appended to an array: `$a[]`, the target of an assignment.
    Append(Box<Expression>),
    /// An instance creation with one argument per line and a trailing comma.
    NewOnePerLine {
        /// The class as written.
        class: String,
        /// The constructor's arguments.
        arguments: Vec<Argument>,
    },
    /// A call whose arguments after the first each start a line, at the statement's own indent:
    /// Java's `String.join("", "a",` over lines, for a text kept in chunks.
    ContinuedCall {
        /// The called function.
        callee: Box<Expression>,
        /// The arguments, the first on the call's line.
        arguments: Vec<Argument>,
    },
    /// A call whose arguments each start a line, at the statement's own indent: Java's
    /// `Map.ofEntries(` over lines, for a table of entries.
    LinesCall {
        /// The called function.
        callee: Box<Expression>,
        /// The arguments, one per line.
        arguments: Vec<Argument>,
    },
    /// An annotation used as the value of an annotation member: `@ApiResponse(code = "200")`.
    Annotation(Attribute),
    /// Several annotations as the value of an annotation member, one per line inside braces.
    AnnotationArray(Vec<Attribute>),
}

/// A PHP closure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
    /// Its modifiers: `static`.
    pub modifiers: Vec<Modifier>,
    /// Its parameters.
    pub parameters: Vec<Parameter>,
    /// Its return type.
    pub returns: Option<TypeUse>,
    /// What it runs.
    pub body: ClosureBody,
}

/// What a closure runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosureBody {
    /// An arrow function's value: `fn () => value`.
    Value(Expression),
    /// A block of statements: `function () { ... }`.
    Statements(Vec<Statement>),
}

/// A piece of an interpolated string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterpolatedPart {
    /// Text, escaped for a double-quoted string.
    Text(String),
    /// An expression written in braces: `{$name}`.
    Embedded(Expression),
    /// An expression written with its `repr`: `{self.name!r}` (Python).
    Repr(Expression),
}

/// The logical operators of [`Expression::Logical`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOperator {
    /// `&&`.
    And,
    /// `||`.
    Or,
}

/// An arm of a PHP `match`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchArm {
    /// The matched value; `None` for the `default` arm.
    pub condition: Option<Expression>,
    /// The arm's value.
    pub value: Expression,
}

/// One entry of a PHP array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayEntry {
    /// The key: an integer or a string literal; `None` takes the next integer key.
    pub key: Option<Expression>,
    /// The value.
    pub value: Expression,
}

impl ArrayEntry {
    /// An entry with the next integer key.
    #[must_use]
    pub fn listed(value: Expression) -> Self {
        Self { key: None, value }
    }

    /// An entry under `key`.
    #[must_use]
    pub fn keyed(key: Expression, value: Expression) -> Self {
        Self {
            key: Some(key),
            value,
        }
    }
}

/// How a PHP array is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrayLayout {
    /// As Nette's dumper writes a value: on one line when it fits the line width and holds no
    /// newline, else one entry per line with a trailing comma; the keys of a list are left out.
    Wrapped,
    /// One entry per line, always, with a trailing comma; `[]` when empty. A nested
    /// [`ArrayLayout::Wrapped`] array is written as the dumper writes it on its own.
    OnePerLine,
    /// One line, always, whatever its width, with no trailing comma: an array written inside code
    /// rather than dumped as a value.
    Inline,
    /// As PHP's `var_export` writes it: `array (`, each entry on a line two spaces in as
    /// `key => value,` with its integer key written, then `)`. Its values are scalars, since
    /// `var_export` writes a nested array differently.
    Exported,
}

/// How a [`Expression::SplitCall`] splits when it does not fit one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallSplit {
    /// The arguments hugged on one indented line when they fit there, else one per line.
    HugOrExplode,
    /// One argument per line, with a trailing comma.
    Explode,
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
