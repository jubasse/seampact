//! The api-declarations builder: which records, interfaces, enums and exceptions an api has in a
//! language, with their members, nullability and validation attributes, over the plan.

pub(crate) mod declaration_parts;
mod exception_declarations;
pub(crate) mod file_names;
pub(crate) mod handler_access_declarations;
pub(crate) mod identity_declarations;
mod operation_declarations;
mod schema_declarations;

use seampact_ir::{ContractIr, EnumId, ErrorCode, IdentityId, OperationId, Refinements, SchemaId};
use seampact_plan::Collected;
use seampact_plan::server_forms::{KeptForms, Refusals};
use seampact_target::{TargetFailure, TargetId};

use crate::api_layout::ApiLayout;
use crate::language_rules::LanguageRules;
use crate::not_ported::builder_not_ported;
use crate::php_class_file::PhpClassFile;
use crate::tree::{Attribute, Declaration, Import};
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
    /// The target, named by the refusals.
    pub target: TargetId,
    /// The names of the api's classes, with the identities the target claimed.
    pub layout: &'run ApiLayout,
}

/// The declarations of one api, in the order the family prints them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ApiDeclarations {
    /// Each declaration with what it declares.
    pub declarations: Vec<ApiDeclaration>,
}

/// One declaration of the api, with the file it is written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiDeclaration {
    /// What it declares.
    pub role: DeclarationRole,
    /// The declaration.
    pub declaration: Declaration,
    /// The namespace of its file; `None` for the global one.
    pub namespace: Option<String>,
    /// The imports its names need, sorted as the language writes them.
    pub imports: Vec<Import>,
    /// The names its file claimed, for a target that decorates the declaration and needs more.
    pub names: PhpClassFile,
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
    /// The abstract exception every declared error of the api extends.
    ErrorBase,
    /// A part of an operation's input or answer.
    OperationPart {
        /// The operation.
        operation: OperationId,
        /// The part.
        part: OperationPart,
    },
    /// A type of an identity.
    Identity {
        /// The identity.
        identity: IdentityId,
        /// The type.
        part: IdentityPart,
    },
}

/// A type of an identity the builder declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdentityPart {
    /// The interface of the authenticate hook.
    Hook,
    /// The credentials its hook receives.
    Credentials,
    /// The principal its hook returns.
    Principal,
    /// The interface of the principal's member accessors.
    PrincipalMembers,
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
    /// The page a paged list's handler returns.
    Page,
    /// The scopes the operation runs in.
    Scopes,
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
    /// Where the handler gets the principal and the scopes.
    pub handler_access: HandlerAccessForm,
    /// The interfaces the api's exception base implements, fully qualified.
    pub exception_interfaces: &'static [&'static str],
    /// The class a handler answers instead of the generated page, by paging style id, for a
    /// style the framework pages natively.
    pub native_page_classes: &'static [(&'static str, &'static str)],
    /// The interface every authenticate hook extends.
    pub authenticate_hook: &'static str,
    /// The class a hook receives with the request.
    pub authenticate_call: &'static str,
    /// How the app registers a hook, a sentence ending the hook interface's comment.
    pub hook_registration: &'static str,
}

impl DeclarationIdioms {
    /// Whether the handler's input holds the principal and the scopes.
    #[must_use]
    pub const fn handler_access_on_input(&self) -> bool {
        matches!(self.handler_access, HandlerAccessForm::OnInput)
    }
}

/// Where a target hands its handler the principal and the scopes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlerAccessForm {
    /// The input class takes `principal` and `scopes` beside its wire parts.
    OnInput,
    /// The target's own request class reads them; the input holds the wire parts only.
    OnRequest,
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
/// The enums and objects come first, then the exceptions, the operations in the kept order and
/// the identities the layout claimed.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold, and for a declaration form the
/// language of `input` has no builder for yet: a Java record, a Python dataclass or base enum.
pub fn build_api_declarations(
    input: &ApiDeclarationsInput<'_>,
) -> Result<Collected<ApiDeclarations>, TargetFailure> {
    require_php_forms(input.idioms)?;

    let mut builder = Builder {
        input,
        refusals: Refusals::new(input.target),
        declarations: Vec::new(),
    };

    builder.schema_declarations()?;
    builder.exception_declarations();
    builder.operation_declarations()?;
    builder.identity_declarations()?;

    Ok(Collected {
        plan: ApiDeclarations {
            declarations: builder.declarations,
        },
        refusals: builder.refusals.into_refusals(),
    })
}

/// What the builder walks with: its input, the refusals found and the declarations built.
struct Builder<'run> {
    input: &'run ApiDeclarationsInput<'run>,
    refusals: Refusals,
    declarations: Vec<ApiDeclaration>,
}

impl Builder<'_> {
    /// Adds `declaration` of `role`, written in `file`, with the namespace and imports `file`
    /// claimed.
    fn push(&mut self, role: DeclarationRole, file: &PhpClassFile, declaration: Declaration) {
        let namespace = (!file.namespace().is_empty()).then(|| file.namespace().to_owned());

        self.declarations.push(ApiDeclaration {
            role,
            declaration,
            namespace,
            imports: file.imports(),
            names: file.clone(),
        });
    }
}

// Only the PHP forms have a builder; a Java record or a Python class form is refused by name.
fn require_php_forms(idioms: &DeclarationIdioms) -> Result<(), TargetFailure> {
    if matches!(idioms.record_form, RecordForm::PromotedConstructor)
        && matches!(idioms.enum_form, EnumForm::Backed)
    {
        return Ok(());
    }

    Err(builder_not_ported("build_api_declarations"))
}
