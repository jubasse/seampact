//! The api-declarations builder: which records, interfaces, enums and exceptions an api has in a
//! language, with their members, nullability and validation attributes, over the plan.

use seampact_ir::{ContractIr, EnumId, ErrorCode, IdentityId, OperationId, Refinements, SchemaId};
use seampact_plan::Collected;
use seampact_plan::server_forms::KeptForms;
use seampact_target::TargetFailure;

use crate::language_rules::LanguageRules;
use crate::not_ported::builder_not_ported;
use crate::tree::{Attribute, Declaration};
use crate::type_mapping::TypeMapping;

/// What the builder reads.
#[derive(Debug, Clone, Copy)]
pub struct ApiDeclarationsInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The forms the entry keeps.
    pub kept: &'run KeptForms,
    /// The language's rules.
    pub rules: &'run LanguageRules,
    /// The language's type mapping.
    pub types: &'run TypeMapping,
    /// The family's declaration idioms.
    pub idioms: &'run DeclarationIdioms,
}

/// The declarations of one api, in the order the family prints them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ApiDeclarations {
    /// Each declaration with what it declares.
    pub declarations: Vec<ApiDeclaration>,
}

/// One declaration of the api.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiDeclaration {
    /// What it declares.
    pub role: DeclarationRole,
    /// The declaration.
    pub declaration: Declaration,
}

/// What an api declaration declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclarationRole {
    /// An object schema's record.
    Schema(SchemaId),
    /// An enum.
    Enum(EnumId),
    /// An error's exception.
    Error(ErrorCode),
    /// A part of an operation's input or answer.
    OperationPart {
        /// The operation.
        operation: OperationId,
        /// The part.
        part: OperationPart,
    },
    /// An identity's credentials or principal type.
    Identity(IdentityId),
}

/// A part of an operation the builder declares a type for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationPart {
    /// The whole input.
    Input,
    /// The path parameters.
    Path,
    /// The query parameters.
    Query,
    /// The header parameters.
    Headers,
    /// The answer of one status.
    Response(u16),
    /// The result union of the answers.
    Result,
    /// The errors.
    Errors,
}

/// How a family's language declares what the builder decides.
#[derive(Debug, Clone, Copy)]
pub struct DeclarationIdioms {
    /// How a record is declared.
    pub record_form: RecordForm,
    /// How an enum is declared.
    pub enum_form: EnumForm,
    /// The runtime class an error's exception extends.
    pub exception_base: &'static str,
    /// The validation attributes of a member's refinements.
    pub validation_attributes: fn(&Refinements) -> Vec<Attribute>,
}

/// How a record is declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordForm {
    /// A Java `record`.
    Record,
    /// A final readonly class with a promoted constructor (PHP).
    PromotedConstructor,
    /// A class with annotated fields under a decorator (a Python dataclass), named here.
    DecoratedClass(&'static str),
}

/// How an enum is declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnumForm {
    /// A backed enum (`enum E: string`, an enum with a value constructor).
    Backed,
    /// A class extending the named base (`StrEnum`).
    Base(&'static str),
}

/// The declarations of the api `input` describes, with the refusals found while building them.
///
/// # Errors
///
/// [`TargetFailure::Internal`] until the PHP builder brief ports the body.
pub fn build_api_declarations(
    input: &ApiDeclarationsInput<'_>,
) -> Result<Collected<ApiDeclarations>, TargetFailure> {
    let _ = input;

    Err(builder_not_ported("build_api_declarations"))
}
