//! The code model of the PHP, Python and Java generators.
//!
//! A native family builds a [`SourceFile`] tree and prints it with [`print_source_file`] under
//! its language's [`LanguageRules`] ([`PHP`], [`PYTHON`], [`JAVA`]); the 1.x layout of each
//! language is kept until its formatting change.

mod access_facts;
mod api_declarations;
mod api_interface;
mod api_layout;
mod asked_requirements;
mod checked_types;
mod class_file;
mod contract_class;
mod contract_facts;
mod doc_comments;
mod expression_builders;
mod identifier_names;
mod language_rules;
mod languages;
mod printer;
mod route_helpers;
mod string_literal;
mod tree;
mod type_mapping;

pub use access_facts::{
    AccessPresence, AskedCallers, PrincipalFacts, RightAsk, asked_caller_presence, asked_callers,
    output_rights, principal_facts, refuse_open_variant, refuse_other_scopes,
    refuse_restricted_items, refuse_scope_sources, refuse_several_principals, refuse_unheld_rights,
    right_asks, rights_of_response, root_schema, scope_ids, scope_presences, subject_presence,
};
pub use api_declarations::declaration_parts::{
    class_declaration, class_members, doc_lines, interface_declaration, method, parameter,
    positional, public_constant, public_method, self_constant, this_member,
};
pub use api_declarations::{
    ApiDeclaration, ApiDeclarations, ApiDeclarationsInput, DeclarationIdioms, DeclarationRole,
    HandlerAccessForm, IdentityPart, OperationPart, build_api_declarations,
};

pub use api_interface::api_interface_declaration;
pub use api_layout::{ApiLayout, IdentityClasses, OperationNames};
pub use asked_requirements::{
    AskedRequirement, RequirementMember, RequirementName, RequirementParams,
    api_unauthenticated_codes, asked_requirements, requirement_declarations, requirement_names,
    unauthenticated_codes,
};
pub use checked_types::CheckedTypes;
pub use class_file::{PhpClassFile, short_name_of};
pub use contract_class::{BoundaryNames, ContractClassInput, contract_class_declaration};
pub use contract_facts::{
    AccessIdentity, NameCase, NameClaims, access_identity, endpoints_owner, enum_case_segments,
    identity_of, is_signed, principal_schema, schemes_of, type_identifier,
};
pub use doc_comments::{doc_comment_of, doc_text, opening_fence};
pub use expression_builders::{
    call_on, function_call, instance, member_of, named_argument, static_call, static_member,
};
pub use identifier_names::{identifier_of, member_identifier_of, split_wire_name};
pub use language_rules::{
    AttributeSyntax, BlockSyntax, DeclarationSyntax, DocCommentSyntax, EnumCaseSyntax, FileSyntax,
    GenericSyntax, ImportSyntax, Keywords, LanguageRules, ListSyntax, MethodSyntax, ModifierSyntax,
    NullableSyntax, Operators, ParentSyntax, ReturnPosition, ShortDocs, StringEscapes,
    TypePosition, TypeSyntax, fits,
};
pub use languages::{
    JAVA, JAVA_TYPES, JavaFile, JavaTypeMapper, PHP, PHP_LARAVEL, PHP_TYPES, PYTHON, Presence,
    RecordComponent, boxed, class_constant, dumped, exported, index_of, is_decimal, java_classes,
    php_doc_type, php_param_doc_line, php_param_type, php_property_type, python_float_text,
    python_import_groups, python_local_imports, record_members, redacted_to_string, variable,
};
pub use printer::{
    print_arguments, print_expression, print_source_file, print_statements, print_type_use,
};
pub use route_helpers::{
    RouteHelperClasses, RouteHelpersInput, claim_route_helper_classes, route_helper_declarations,
};
pub use string_literal::string_literal;
pub use tree::{
    Argument, ArrayEntry, ArrayLayout, Attribute, BinaryOperator, CallSplit, Closure, ClosureBody,
    Constant, Declaration, DeclarationKind, EnumCase, Expression, Field, Import, ImportKind,
    InterpolatedPart, Item, LogicalOperator, MatchArm, Member, Method, Modifier, Parameter,
    SourceFile, Statement, TypeUse, Visibility,
};
pub use type_mapping::{TypeMapping, TypeNames, is_nullable, map_type_use};
