//! Who is calling, as each operation's handler reads it (ADR 0012 "Open tenancy"): the principal
//! of the operation's identity, in its generated principal class, nullable on an optional-auth
//! route, and the scopes it runs in, in one generated class per operation with one accessor per
//! scope (`HandlerAccessTypes.php`).

use seampact_ir::{Access, Operation};
use seampact_target::{IrLocation, TargetFailure};

use crate::api_declarations::declaration_parts::{
    Constructor, accessor_method, class_members, final_readonly_class,
};
use crate::api_declarations::file_names::class_type;
use crate::api_declarations::{Builder, DeclarationRole, OperationPart};
use crate::api_layout::OperationNames;
use crate::class_file::PhpClassFile;
use crate::contract_facts::identity_of;
use crate::identifier_names::member_identifier_of;
use crate::tree::{Method, TypeUse, Visibility};
use crate::type_mapping::TypeMapping;

/// The member of an input that holds the caller.
pub(crate) const PRINCIPAL_MEMBER: &str = "principal";

/// The member of an input that holds the scopes.
pub(crate) const SCOPES_MEMBER: &str = "scopes";

/// The resolver's value of one scope.
const RESOLVED_SCOPE: &str = "Seampact\\Hooks\\ResolvedScope";

const PRINCIPAL_DOC_ANONYMOUS: &str = "The caller, null for an anonymous caller.";
const PRINCIPAL_DOC: &str = "The caller.";
const SCOPES_DOC: &str = "The scopes the operation runs in, as their resolvers resolved them.";

/// What an input of placement `Input` takes beside its wire parts.
#[derive(Debug, Default)]
pub(crate) struct InputAccess {
    /// The members promoted, in order.
    pub(crate) members: Vec<String>,
    /// The accessor of each member.
    pub(crate) accessors: Vec<Method>,
}

impl Builder<'_> {
    /// Promotes `principal` and `scopes` on the constructor of the input of `operation`, private,
    /// so a JSON encoding or a serializer of the input never writes them; returns the members and
    /// their accessors.
    pub(crate) fn promote_handler_access(
        &self,
        constructor: &mut Constructor,
        input_file: &mut PhpClassFile,
        operation: &Operation,
        names: &OperationNames,
    ) -> InputAccess {
        let mut access = InputAccess::default();

        if let Some(principal) = self.principal_class(operation) {
            let nullable = matches!(operation.access, Access::Optional(_));
            let written = class_type(input_file, principal);
            let type_use = if nullable {
                written.nullable()
            } else {
                written
            };

            promote_private(
                constructor,
                PRINCIPAL_MEMBER,
                type_use.clone(),
                self.input.types,
            );

            let doc = if nullable {
                PRINCIPAL_DOC_ANONYMOUS
            } else {
                PRINCIPAL_DOC
            };

            access.members.push(PRINCIPAL_MEMBER.to_owned());
            access.accessors.push(accessor_method(
                PRINCIPAL_MEMBER,
                vec![doc.to_owned()],
                type_use,
            ));
        }

        if let Some(scopes) = &names.scopes {
            let type_use = class_type(input_file, scopes);

            promote_private(
                constructor,
                SCOPES_MEMBER,
                type_use.clone(),
                self.input.types,
            );
            access.members.push(SCOPES_MEMBER.to_owned());
            access.accessors.push(accessor_method(
                SCOPES_MEMBER,
                vec![SCOPES_DOC.to_owned()],
                type_use,
            ));
        }

        access
    }

    /// The generated principal class of the operation's identity, `None` on a public route.
    pub(crate) fn principal_class(&self, operation: &Operation) -> Option<&str> {
        let identity = identity_of(operation)?;

        self.input
            .layout
            .identity(identity.as_str())
            .map(|classes| classes.principal.as_str())
    }

    /// The scopes class of an operation that runs in at least one scope, outermost first.
    pub(crate) fn scopes_declaration(
        &mut self,
        operation: &Operation,
        names: &OperationNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let Some(class) = &names.scopes else {
            return Ok(());
        };

        let mut file = PhpClassFile::new(self.input.rules, class);
        let resolved_scope = class_type(&mut file, RESOLVED_SCOPE);
        let id = &operation.id;
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!(
                "The scopes operation '{id}' runs in, outermost first, each as its scope resolver resolved it."
            )],
        );
        let mut constructor = Constructor::default();
        let mut accessors = Vec::new();
        let mut members: Vec<(String, String)> = Vec::new();

        for (index, scope) in operation.scopes.iter().enumerate() {
            let scope_at = at.below(&["scopes", &index.to_string()]);
            let scope_name = scope.scope.as_str();
            let Some(member) = member_identifier_of(self.input.rules, scope_name, None)? else {
                self.refusals.inconsistent(
                    "scope.no-segment",
                    &format!("The scope '{scope_name}' yields no name segment"),
                    &scope_at,
                );

                continue;
            };

            if let Some((_, claimed)) = members
                .iter()
                .find(|(known, _)| known.eq_ignore_ascii_case(&member))
            {
                self.refusals.add(
                    "name.collision",
                    format!(
                        "The accessor '{member}()' would be written for both scopes '{claimed}' and '{scope_name}' of operation '{id}'."
                    ),
                    "Rename one of the scopes in the contract.",
                    &scope_at,
                );

                continue;
            }

            members.push((member.clone(), scope_name.to_owned()));
            promote_private(
                &mut constructor,
                &member,
                resolved_scope.clone(),
                self.input.types,
            );
            accessors.push(accessor_method(
                &member,
                vec![format!(
                    "The scope '{scope_name}': its id and the value its resolver loaded."
                )],
                resolved_scope.clone(),
            ));
        }

        let mut methods = vec![constructor.into_method(Visibility::Public, Vec::new())];

        methods.extend(accessors);
        declaration.members = class_members(Vec::new(), methods);

        self.push(
            DeclarationRole::OperationPart {
                operation: operation.id.clone(),
                part: OperationPart::Scopes,
            },
            &file,
            declaration,
        );

        Ok(())
    }
}

fn promote_private(
    constructor: &mut Constructor,
    name: &str,
    type_use: TypeUse,
    types: &TypeMapping,
) {
    constructor.promote_with(name, type_use, types, |parameter| {
        parameter.visibility = Some(Visibility::Private);
    });
}
