//! A type declaration and its members.

use crate::tree::{Argument, Expression, Statement, TypeUse};

/// A class, interface, record or enum declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// What the declaration declares.
    pub kind: DeclarationKind,
    /// Its name.
    pub name: String,
    /// Its doc comment, one entry per line; empty for none.
    pub doc: Vec<String>,
    /// Its attributes, annotations or decorators.
    pub attributes: Vec<Attribute>,
    /// Its visibility; `None` where the language writes none on a type.
    pub visibility: Option<Visibility>,
    /// Its modifiers, in the order printed.
    pub modifiers: Vec<Modifier>,
    /// The types it extends: one class in PHP and Java, the bases in Python.
    pub extends: Vec<TypeUse>,
    /// The interfaces it implements; Python lists them after `extends`.
    pub implements: Vec<TypeUse>,
    /// The subtypes a Java `sealed` type permits; empty for none.
    pub permits: Vec<TypeUse>,
    /// Its members, in the order printed.
    pub members: Vec<Member>,
}

impl Declaration {
    /// A declaration of `kind` named `name`, with every other part empty.
    #[must_use]
    pub fn new(kind: DeclarationKind, name: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            extends: Vec::new(),
            implements: Vec::new(),
            permits: Vec::new(),
            members: Vec::new(),
        }
    }
}

/// What a declaration declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclarationKind {
    /// A class.
    Class,
    /// An interface (a `Protocol` base in Python, given in `extends`).
    Interface,
    /// A record: a Java `record` whose fields are its components; a class elsewhere.
    Record,
    /// A Java annotation type: `@interface`, its methods the annotation's attributes.
    AnnotationType,
    /// An enum, backed by `backing` when the language writes one (`enum E: string` in PHP).
    Enum {
        /// The backing type.
        backing: Option<TypeUse>,
    },
}

/// A member of a declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Member {
    /// A class constant.
    Constant(Constant),
    /// A field, a property or a record component.
    Field(Field),
    /// A method or a constructor.
    Method(Method),
    /// An enum case.
    EnumCase(EnumCase),
    /// A type nested in the declaration (Java).
    Declaration(Declaration),
}

/// A class constant: `const` in PHP, `static final` in Java, a class attribute in Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Constant {
    /// Its name.
    pub name: String,
    /// Its doc comment lines.
    pub doc: Vec<String>,
    /// Its visibility.
    pub visibility: Option<Visibility>,
    /// Its type, written where the language declares one.
    pub type_use: Option<TypeUse>,
    /// Its value.
    pub value: Expression,
}

/// A field, a property or a record component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Its name.
    pub name: String,
    /// Its doc comment lines.
    pub doc: Vec<String>,
    /// Its attributes.
    pub attributes: Vec<Attribute>,
    /// Its visibility.
    pub visibility: Option<Visibility>,
    /// Its modifiers.
    pub modifiers: Vec<Modifier>,
    /// Its type.
    pub type_use: Option<TypeUse>,
    /// Its initial value.
    pub default: Option<Expression>,
}

/// A method; a constructor is the method the language names so (`__construct`, `__init__`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    /// Its name.
    pub name: String,
    /// Its doc comment lines.
    pub doc: Vec<String>,
    /// Its attributes.
    pub attributes: Vec<Attribute>,
    /// Its visibility.
    pub visibility: Option<Visibility>,
    /// Its modifiers.
    pub modifiers: Vec<Modifier>,
    /// Its parameters.
    pub parameters: Vec<Parameter>,
    /// Its return type; `None` writes none (Java writes `void`).
    pub returns: Option<TypeUse>,
    /// The exceptions it declares (`throws` in Java).
    pub throws: Vec<TypeUse>,
    /// The value an annotation attribute takes when the annotation gives none (Java `default`).
    pub default_value: Option<Expression>,
    /// Its body; `None` for an abstract or interface method.
    pub body: Option<Vec<Statement>>,
}

impl Method {
    /// A method named `name`, with every other part empty.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            doc: Vec::new(),
            attributes: Vec::new(),
            visibility: None,
            modifiers: Vec::new(),
            parameters: Vec::new(),
            returns: None,
            throws: Vec::new(),
            default_value: None,
            body: None,
        }
    }
}

/// A parameter of a method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// Its name.
    pub name: String,
    /// Its attributes.
    pub attributes: Vec<Attribute>,
    /// The visibility of a promoted PHP constructor parameter.
    pub visibility: Option<Visibility>,
    /// Its modifiers (`readonly` on a promoted parameter, `final` in Java).
    pub modifiers: Vec<Modifier>,
    /// Its type.
    pub type_use: Option<TypeUse>,
    /// Its default value.
    pub default: Option<Expression>,
}

/// An enum case, with its backing value when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumCase {
    /// Its name.
    pub name: String,
    /// Its doc comment lines.
    pub doc: Vec<String>,
    /// Its attributes.
    pub attributes: Vec<Attribute>,
    /// Its value: `case A = 'a'`, `A = "a"`, `A("a")`.
    pub value: Option<Expression>,
}

/// An attribute, annotation or decorator: `#[A(x)]`, `@a(x)`, `@A(x)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// Its name as written.
    pub name: String,
    /// Its arguments; none writes no parentheses.
    pub arguments: Vec<Argument>,
}

/// A member's or a type's visibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Public.
    Public,
    /// Protected.
    Protected,
    /// Private.
    Private,
}

/// A modifier of a declaration, a member or a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modifier {
    /// `final`.
    Final,
    /// `abstract`.
    Abstract,
    /// `readonly`.
    Readonly,
    /// `static`.
    Static,
    /// `async` (Python).
    Async,
    /// `sealed` (Java).
    Sealed,
    /// `transient` (Java).
    Transient,
}
