//! The tree a native family builds and the printer writes: files, declarations, statements,
//! expressions and type uses, plain public data shared by PHP, Python and Java.

mod declaration;
mod expression;
mod statement;
mod type_use;

pub use declaration::{
    Attribute, Constant, Declaration, DeclarationKind, EnumCase, Field, Member, Method, Modifier,
    Parameter, Visibility,
};
pub use expression::{
    Argument, ArrayEntry, ArrayLayout, BinaryOperator, CallSplit, Closure, ClosureBody, Expression,
    InterpolatedPart, LogicalOperator, MatchArm,
};
pub use statement::Statement;
pub use type_use::TypeUse;

/// One generated source file: its namespace or package, its imports and its declarations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceFile {
    /// The PHP namespace or the Java package; `None` for a Python module.
    pub namespace: Option<String>,
    /// The module docstring of a Python file, one entry per line; empty for none.
    pub doc: Vec<String>,
    /// The imports, in groups printed one blank line apart, each in the order given.
    pub import_groups: Vec<Vec<Import>>,
    /// The top-level items, in the order printed.
    pub items: Vec<Item>,
}

/// A top-level item of a file: a type declaration or a free function. Nothing assumes that a
/// function lives in a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A class, interface, record or enum.
    Declaration(Declaration),
    /// A function outside any declaration (a Python module function).
    Function(Method),
    /// Statements at the top level of the file (a PHP routes or config script).
    Script(Vec<Statement>),
}

/// One import line: a PHP `use`, a Python `import` or a Java `import`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The imported path as the language writes it (`App\Models\Task`, `seampact.runtime`,
    /// `java.util.List`); a Python path starting with `.` is a sibling module.
    pub path: String,
    /// The local alias, when the import renames the path.
    pub alias: Option<String>,
    /// What the path names; a function import is PHP's `use function`.
    pub kind: ImportKind,
}

/// What an import names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImportKind {
    /// A class, a namespace or a module.
    #[default]
    Class,
    /// A function (PHP's `use function`).
    Function,
    /// A name of a module, `from <module> import <name>` (Python); the path is
    /// `<module>.<name>`, and consecutive names of one module share a statement.
    Member,
}
