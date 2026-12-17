//! What the printer needs to know of a language: its layout, block, comment, string, keyword,
//! operator, type and import syntax. A language is one `const` of this type (`languages/`).

use seampact_target::{CodeLanguage, CodeStyle};

/// The syntax rules of one language. The values are the 1.x layout of its printer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LanguageRules {
    /// The language.
    pub language: CodeLanguage,
    /// The spaces of one indent level; the entry's `indent` option overrides it.
    pub indent_width: usize,
    /// The column a line may reach; see [`fits`].
    pub line_width: usize,
    /// What a file writes before its imports.
    pub file: FileSyntax,
    /// The blank lines between two top-level declarations, and after the imports.
    pub declaration_gap: usize,
    /// How a class, interface, enum or method opens and closes its body.
    pub declaration_blocks: BlockSyntax,
    /// How an `if` or an `else` opens and closes its body.
    pub control_blocks: BlockSyntax,
    /// What ends a simple statement or a member.
    pub terminator: &'static str,
    /// What starts a line comment.
    pub line_comment: &'static str,
    /// How a doc comment is written.
    pub doc_comment: DocCommentSyntax,
    /// How a string literal is quoted and escaped.
    pub string_escapes: StringEscapes,
    /// The keywords and literal words.
    pub keywords: Keywords,
    /// The operators.
    pub operators: Operators,
    /// What prefixes a variable or a parameter name: `$` in PHP.
    pub variable_sigil: &'static str,
    /// Whether visibility and modifier keywords are written.
    pub modifiers: ModifierSyntax,
    /// How an attribute, annotation or decorator is written.
    pub attributes: AttributeSyntax,
    /// What separates a named argument's name from its value.
    pub named_argument: &'static str,
    /// How a type is written.
    pub types: TypeSyntax,
    /// How an import line is written.
    pub imports: ImportSyntax,
    /// How a declaration's header names its kind and its parents.
    pub declarations: DeclarationSyntax,
    /// How a method's header is written.
    pub methods: MethodSyntax,
    /// How an enum case is written.
    pub enum_cases: EnumCaseSyntax,
    /// What a list literal is written with.
    pub lists: ListSyntax,
    /// What declares a class constant.
    pub constant_keyword: &'static str,
    /// The house formatter whose layout the printed source follows.
    pub style: CodeStyle,
}

impl LanguageRules {
    /// These rules with `indent_width` spaces per level, for the entry's `indent` option.
    #[must_use]
    pub const fn with_indent_width(self, indent_width: usize) -> Self {
        Self {
            indent_width,
            ..self
        }
    }

    /// These rules laid out as `style` lays the source out.
    #[must_use]
    pub const fn with_style(self, style: CodeStyle) -> Self {
        Self { style, ..self }
    }

    /// Whether the source is laid out as Laravel Pint's `laravel` preset leaves it.
    #[must_use]
    pub const fn follows_pint(&self) -> bool {
        matches!(self.style, CodeStyle::LaravelPint)
    }
}

/// Whether `line` stays within the language's line width, counted in characters, as the 1.x
/// printers count it.
#[must_use]
pub fn fits(rules: &LanguageRules, line: &str) -> bool {
    line.chars().count() <= rules.line_width
}

/// What a file writes before its imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSyntax {
    /// The opening lines, one blank line after each (`<?php`, `declare(strict_types=1);`).
    pub opening: &'static [&'static str],
    /// The keyword of the namespace or package line, when the language has one.
    pub namespace_keyword: Option<&'static str>,
    /// What separates the segments of a qualified class name (`\` in PHP, `.` elsewhere).
    pub namespace_separator: char,
    /// The extension of a file holding one class, with its dot.
    pub extension: &'static str,
}

/// How a body opens and closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockSyntax {
    /// `{` alone on the next line, `}` alone (PSR-12 classes and methods).
    BracesOnNextLine,
    /// ` {` at the end of the header, `}` alone; a condition is in parentheses.
    BracesOnSameLine,
    /// `:` at the end of the header, the body indented, no close; a condition is bare.
    Colon,
}

/// How a doc comment is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocCommentSyntax {
    /// A block before the documented item.
    Block {
        /// The opening line.
        open: &'static str,
        /// The prefix of each text line.
        line_prefix: &'static str,
        /// The closing line.
        close: &'static str,
        /// How a one-line doc of a constant, a field or an enum case is written.
        short: ShortDocs,
    },
    /// A docstring, the first statement of the documented body.
    Docstring,
}

/// How a one-line member doc is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortDocs {
    /// On one line: `/** text */`.
    OneLine,
    /// As a block, like every other doc.
    Block,
}

/// The string-literal escapes of a language (`string_literal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringEscapes {
    /// Nette's dumper: single quotes unless a control character needs double quotes.
    Php,
    /// ruff's quotes, ASCII only, as the 1.x `printer.py`.
    Python,
    /// `JavaPoet`: double quotes, Java escapes.
    Java,
}

/// The keywords and literal words of a language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keywords {
    /// The null literal.
    pub null: &'static str,
    /// The true literal.
    pub true_literal: &'static str,
    /// The false literal.
    pub false_literal: &'static str,
    /// The current instance.
    pub this: &'static str,
    /// The instance-creation keyword, when the language has one.
    pub new: Option<&'static str>,
    /// The keyword that throws.
    pub throw: &'static str,
    /// The keyword that returns.
    pub return_keyword: &'static str,
    /// The keyword of a conditional.
    pub if_keyword: &'static str,
    /// The keyword of its other branch.
    pub else_keyword: &'static str,
    /// The statement of an empty body, when the language needs one (`pass`).
    pub empty_body: Option<&'static str>,
}

/// The operators of a language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operators {
    /// Logical and.
    pub and: &'static str,
    /// Logical or.
    pub or: &'static str,
    /// Negation, written before its operand with no space added.
    pub not: &'static str,
    /// Value equality.
    pub equal: &'static str,
    /// Value inequality.
    pub not_equal: &'static str,
    /// The comparison of a null test (`===`, `is`, `==`).
    pub is_null: &'static str,
    /// The comparison of a non-null test (`!==`, `is not`, `!=`).
    pub is_not_null: &'static str,
    /// The instance member access.
    pub member: &'static str,
    /// The static member access.
    pub static_member: &'static str,
    /// The assignment.
    pub assign: &'static str,
}

/// Whether a language writes visibility and modifier keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModifierSyntax {
    /// `public`, `final`, `static` and the others are written.
    Keywords,
    /// None is written (Python).
    Unwritten,
}

/// How an attribute is written: `open`, the name, the arguments in parentheses, `close`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttributeSyntax {
    /// What precedes the name.
    pub open: &'static str,
    /// What follows the arguments.
    pub close: &'static str,
    /// Whether the attributes of one parameter share one `open`...`close` pair, separated by
    /// commas (PHP).
    pub grouped_on_parameters: bool,
}

/// How a type is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeSyntax {
    /// How a nullable type is written.
    pub nullable: NullableSyntax,
    /// The brackets of type arguments; `None` writes the name alone.
    pub generic: Option<GenericSyntax>,
    /// Where a parameter's or a field's type sits.
    pub position: TypePosition,
    /// Where a method's return type sits.
    pub return_position: ReturnPosition,
}

/// How a nullable type is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NullableSyntax {
    /// A prefix: `?T`.
    Prefix(&'static str),
    /// A suffix: `T | None`.
    Suffix(&'static str),
    /// Not written: every reference admits null (Java).
    Unwritten,
}

/// The brackets of type arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenericSyntax {
    /// The opening bracket.
    pub open: &'static str,
    /// The closing bracket.
    pub close: &'static str,
}

/// Where a parameter's or a field's type sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypePosition {
    /// Before the name: `string $name`, `String name`.
    BeforeName,
    /// After the name: `name: str`.
    AfterName {
        /// What separates the name from the type.
        separator: &'static str,
    },
}

/// Where a method's return type sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReturnPosition {
    /// Before the method's name; `void` when the method returns nothing.
    BeforeName {
        /// The word of no return type.
        void: &'static str,
    },
    /// After the parameters: `): T`, `) -> T`.
    AfterParameters {
        /// What separates the parameters from the type.
        separator: &'static str,
    },
}

/// How an import line is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSyntax {
    /// `use A\B;` and `use A\B as C;`.
    PhpUse,
    /// `import a.b as c`, and `from . import b as c` for a sibling module `.b`.
    PythonImport,
    /// `import a.b.C;`.
    JavaImport,
}

/// How a declaration's header names its kind and its parents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeclarationSyntax {
    /// The keyword of a class.
    pub class: &'static str,
    /// The keyword of an interface.
    pub interface: &'static str,
    /// The keyword of a record.
    pub record: &'static str,
    /// The keyword of an enum.
    pub enumeration: &'static str,
    /// How the parents are written.
    pub parents: ParentSyntax,
    /// What separates an enum's name from its backing type (`: `), when the language has one.
    pub enum_backing: Option<&'static str>,
}

/// How a declaration's parents are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentSyntax {
    /// `extends A implements B, C`.
    Keywords {
        /// The keyword before the extended types.
        extends: &'static str,
        /// The keyword before the implemented types.
        implements: &'static str,
    },
    /// `(A, B, C)` after the name.
    Bases,
}

/// How a method's header is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MethodSyntax {
    /// The keyword before the name (`function`, `def`), when the language has one.
    pub keyword: Option<&'static str>,
    /// The first parameter of an instance method (`self`), when the language writes one.
    pub receiver: Option<&'static str>,
}

/// How an enum case is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumCaseSyntax {
    /// `case A = 'a';`.
    Case {
        /// The keyword.
        keyword: &'static str,
    },
    /// `A = "a"`.
    Assignment,
    /// `A("a"),`, the last one ending with `;` when members follow.
    Constructor,
}

/// What a list literal is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSyntax {
    /// `[a, b]`.
    Brackets,
    /// A factory call: `List.of(a, b)`.
    Call(&'static str),
}
