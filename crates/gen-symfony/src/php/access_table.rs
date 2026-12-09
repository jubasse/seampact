//! The api's access table, keyed by route name, for the app's `access_control` rules and voters
//! (`AccessTableFile.php`): each operation's access kind, identity, the rights and rules it
//! requires and the scopes it resolves. The per-kind request matchers read the kind from it.

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Declaration, Expression, Member, Modifier, PHP, PhpClassFile,
    class_declaration, doc_lines, dumped, public_constant,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{Access, ContractIr, KnownRequirementRef, Operation};
use seampact_plan::server_forms::{AccessKind, access_kind_of, route_name};
use seampact_target::TargetFailure;

use crate::convention::ClassRole;
use crate::php::names::{PlacedOperation, SymfonyNames};

const KINDS_DOC: &str = "@var list<string>";
const ROUTES_DOC: &str = "@var array<string, array{operation: string, kind: string, identity: ?string, rights: list<string>, rules: list<string>, scopes: list<string>}>";

/// The access table class and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a requirement the form check should have refused.
pub(crate) fn access_table_declaration(
    ir: &ContractIr,
    names: &SymfonyNames,
    operations: &[PlacedOperation<'_>],
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let file = PhpClassFile::new(&PHP, names.class_of(ClassRole::Access)?);
    let mut declaration = class_declaration(
        file.short_name(),
        doc_lines(&format!(
            "The access of each contract route of api '{}', keyed by route name. The kind is the one\nthe request matcher service `seampact.{}.matcher.<kind>` matches.",
            names.api_key(),
            ir.api.id
        )),
        vec![Modifier::Final],
    );
    let kinds = AccessKind::ALL
        .iter()
        .map(|kind| ArrayEntry::listed(dumped(kind.as_str())))
        .collect();
    let mut routes = Vec::with_capacity(operations.len());

    for placed in operations {
        routes.push(ArrayEntry::keyed(
            dumped(&route_name(
                ir.api.id.as_str(),
                placed.operation.id.as_str(),
            )),
            row(ir, placed.operation)?,
        ));
    }

    declaration.members = vec![
        Member::Constant(public_constant(
            "KINDS",
            doc_lines(KINDS_DOC),
            wrapped(kinds),
        )),
        Member::Constant(public_constant(
            "ROUTES",
            doc_lines(ROUTES_DOC),
            wrapped(routes),
        )),
    ];

    Ok((file, declaration))
}

fn row(ir: &ContractIr, operation: &Operation) -> Result<Expression, TargetFailure> {
    let mut rights = Vec::new();
    let mut rules = Vec::new();

    for requirement in &operation.requires {
        match KnownRequirementRef::try_from(requirement) {
            Ok(KnownRequirementRef::Right(right)) => rights.push(right.right.to_string()),
            Ok(KnownRequirementRef::Rule(rule)) => rules.push(rule.rule.to_string()),
            Err(_) => {
                return Err(InternalError::new(format!(
                    "The requirement '{}' of operation '{}' was not refused.",
                    requirement.tag(),
                    operation.id
                ))
                .into());
            }
        }
    }

    let identity = match &operation.access {
        Access::Identity(access) => Expression::StringLiteral(access.identity.to_string()),
        Access::Optional(access) => Expression::StringLiteral(access.identity.to_string()),
        _ => Expression::Null,
    };
    let scopes = operation.scopes.iter().map(|scope| scope.scope.to_string());

    Ok(wrapped(vec![
        ArrayEntry::keyed(dumped("operation"), dumped(operation.id.as_str())),
        ArrayEntry::keyed(
            dumped("kind"),
            dumped(access_kind_of(ir, operation).as_str()),
        ),
        ArrayEntry::keyed(dumped("identity"), identity),
        ArrayEntry::keyed(dumped("rights"), strings(rights)),
        ArrayEntry::keyed(dumped("rules"), strings(rules)),
        ArrayEntry::keyed(dumped("scopes"), strings(scopes)),
    ]))
}

fn strings(values: impl IntoIterator<Item = String>) -> Expression {
    wrapped(
        values
            .into_iter()
            .map(|value| ArrayEntry::listed(dumped(&value)))
            .collect(),
    )
}

fn wrapped(entries: Vec<ArrayEntry>) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries,
    }
}
