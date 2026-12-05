//! The code model of the PHP, Python and Java generators.
//!
//! A native family builds a [`SourceFile`] tree and prints it with [`print_source_file`] under
//! its language's [`LanguageRules`] ([`PHP`], [`PYTHON`], [`JAVA`]); the 1.x layout of each
//! language is kept until its formatting change.

mod api_declarations;
mod language_rules;
mod languages;
mod not_ported;
mod printer;
mod string_literal;
mod tree;
mod type_mapping;

pub use api_declarations::{
    ApiDeclaration, ApiDeclarations, ApiDeclarationsInput, DeclarationIdioms, DeclarationRole,
    EnumForm, OperationPart, RecordForm, build_api_declarations,
};

pub use language_rules::{
    AttributeSyntax, BlockSyntax, CodeLanguage, DeclarationSyntax, DocCommentSyntax,
    EnumCaseSyntax, FileSyntax, GenericSyntax, ImportSyntax, Keywords, LanguageRules, ListSyntax,
    MethodSyntax, ModifierSyntax, NullableSyntax, Operators, ParentSyntax, ReturnPosition,
    ShortDocs, StringEscapes, TypePosition, TypeSyntax, fits,
};
pub use languages::{JAVA, PHP, PYTHON};
pub use printer::{
    print_arguments, print_expression, print_source_file, print_statements, print_type_use,
};
pub use string_literal::string_literal;
pub use tree::{
    Argument, Attribute, BinaryOperator, Constant, Declaration, DeclarationKind, EnumCase,
    Expression, Field, Import, Item, Member, Method, Modifier, Parameter, SourceFile, Statement,
    TypeUse, Visibility,
};
pub use type_mapping::TypeMapping;
