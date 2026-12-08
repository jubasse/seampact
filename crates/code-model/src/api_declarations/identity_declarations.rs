//! The types of each identity a kept operation reads (ADR 0012 "Hooks"): the authenticate hook
//! interface the app registers as the target says, the credentials class its hook receives, one
//! nullable string per scheme, redacted when dumped, and the principal class its hook returns
//! with the interface of its member accessors (`IdentityTypes.php`).

use seampact_ir::{
    Access, ContractIr, Identity, ObjectSchema, Principal, Property, Schema, SchemeId,
    TypeUse as IrTypeUse,
};
use seampact_plan::server_forms::{Delivery, KeptForms, is_sensitive};
use seampact_target::{IrLocation, TargetFailure};

use crate::api_declarations::declaration_parts::{
    Constructor, accessor_method, class_members, debug_info_method, final_readonly_class,
    interface_declaration, redacted_constant, redacted_unless_null, redaction,
};
use crate::api_declarations::file_names::{FileNames, UnimportedNames, class_type};
use crate::api_declarations::{Builder, DeclarationRole, IdentityPart};
use crate::api_layout::IdentityClasses;
use crate::class_file::ClassFile;
use crate::identifier_names::member_identifier_of;
use crate::languages::php_property_type;
use crate::tree::{Expression, Member, Method, TypeUse, Visibility};

const CREDENTIALS_DEBUG_DOC: &str =
    "@return array<string, ?string> each credential redacted, so a dump never shows it";
const STRING_TYPE: &str = "string";

impl Builder<'_> {
    /// The hook, credentials and principal types of each identity the layout claimed.
    pub(crate) fn identity_declarations(&mut self) -> Result<(), TargetFailure> {
        for (identity, classes) in self.input.layout.identities() {
            self.hook_declaration(identity.as_str(), classes);
            self.credentials_declaration(identity.as_str(), classes);
            self.principal_declarations(identity.as_str(), classes)?;
        }

        Ok(())
    }

    fn hook_declaration(&mut self, identity: &str, classes: &IdentityClasses) {
        let idioms = self.input.idioms;
        let mut file = ClassFile::new(self.input.rules, &classes.hook);
        let mut declaration = interface_declaration(file.short_name(), Vec::new());

        declaration.extends = vec![class_type(&mut file, idioms.authenticate_hook)];

        let call = file.name(idioms.authenticate_call);
        let hook = file.name(idioms.authenticate_hook);

        declaration.doc = vec![
            format!(
                "Authenticates the requests of identity '{identity}'; {}.",
                idioms.hook_registration
            ),
            String::new(),
            format!("@extends {hook}<{call}>"),
        ];

        self.push(
            identity_role(identity, IdentityPart::Hook),
            &file,
            declaration,
        );
    }

    fn credentials_declaration(&mut self, identity: &str, classes: &IdentityClasses) {
        let file = ClassFile::new(self.input.rules, &classes.credentials);
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!(
                "The credentials a request presents for identity '{identity}', one per scheme, null when absent."
            )],
        );
        let mut constructor = Constructor::default();
        let mut entries = Vec::new();

        for scheme in schemes_of(self.input.ir, self.input.kept, identity) {
            let Ok(Some(member)) = member_identifier_of(self.input.rules, scheme.as_str(), None)
            else {
                self.refusals.inconsistent(
                    "scheme.no-segment",
                    &format!("The scheme '{scheme}' yields no name segment"),
                    &IrLocation::root().below(&["schemes", scheme.as_str()]),
                );

                continue;
            };

            constructor.promote(
                &member,
                TypeUse::named(STRING_TYPE).nullable(),
                self.input.types,
            );
            entries.push((
                Expression::StringLiteral(member.clone()),
                redacted_unless_null(&member),
            ));
        }

        let debug_info = debug_info_method(CREDENTIALS_DEBUG_DOC, entries);

        declaration.members = class_members(
            vec![redacted_constant()],
            vec![
                constructor.into_method(Visibility::Public, Vec::new()),
                debug_info,
            ],
        );

        self.push(
            identity_role(identity, IdentityPart::Credentials),
            &file,
            declaration,
        );
    }

    // The interface with one accessor per principal member, and the generated principal class
    // implementing it.
    fn principal_declarations(
        &mut self,
        identity: &str,
        classes: &IdentityClasses,
    ) -> Result<(), TargetFailure> {
        let interface_file = ClassFile::new(self.input.rules, &classes.principal_members);
        let mut interface = interface_declaration(
            interface_file.short_name(),
            vec![format!(
                "The principal members of identity '{identity}' the boundary reads; its authenticate hook returns an object implementing it."
            )],
        );
        let mut file = ClassFile::new(self.input.rules, &classes.principal);
        let mut declaration = final_readonly_class(
            file.short_name(),
            vec![format!(
                "The principal of identity '{identity}', as the contract declares it."
            )],
        );

        declaration.implements = vec![class_type(&mut file, &classes.principal_members)];

        let properties = principal_properties(self.input.ir, identity);

        if properties.is_empty() {
            // Without a member every caller of the identity would share one idempotency partition and bucket.
            self.refusals.add(
                "principal.members.none",
                format!(
                    "The principal of identity '{identity}' is not an object schema with at least one member, so the boundary cannot tell its callers apart."
                ),
                "Declare the principal as an object schema with the members that identify a caller (an id).",
                &IrLocation::root().below(&["identities", identity, "principal"]),
            );
        }

        let mut constructor = Constructor::default();
        let mut interface_methods = Vec::new();
        let mut accessors = Vec::new();
        let mut sensitive = Vec::new();

        for (property, at) in properties {
            let Some(member) = member_identifier_of(
                self.input.rules,
                &property.name,
                property.code_name.as_ref(),
            )?
            else {
                self.refusals.inconsistent(
                    "property.no-segment",
                    &format!("The property '{}' yields no name segment", property.name),
                    &at,
                );

                continue;
            };

            if !matches!(property.r#type, IrTypeUse::Scalar(_) | IrTypeUse::Enum(_)) {
                self.refusals.waiting(
                    "principal.member.type",
                    &format!(
                        "The principal member '{}' of identity '{identity}', which is neither a scalar nor an enum,",
                        property.name
                    ),
                    &at.below(&["type"]),
                    Delivery::Consumer,
                );

                continue;
            }

            let member_type = {
                let mut names = FileNames::new(self.input.layout, &mut file);

                php_property_type(property, self.input.types, &mut names)?
            };
            // The interface is another file, which imports nothing for the type.
            let interface_type = {
                let mut names = UnimportedNames::new(self.input.layout, &interface_file);

                php_property_type(property, self.input.types, &mut names)?
            };

            constructor.promote(&member, member_type.clone(), self.input.types);

            if property.sensitive || is_sensitive(&property.r#type) {
                sensitive.push(member.clone());
            }

            interface_methods.push(Method {
                body: None,
                ..accessor_method(&member, Vec::new(), interface_type)
            });
            accessors.push(accessor_method(&member, Vec::new(), member_type));
        }

        let redacted = redaction(&mut constructor.parameters, &sensitive);
        let mut constants = Vec::new();
        let mut methods = vec![constructor.into_method(Visibility::Public, Vec::new())];

        methods.extend(accessors);

        if let Some((constant, debug_info)) = redacted {
            constants.push(constant);
            methods.push(debug_info);
        }

        declaration.members = class_members(constants, methods);
        interface.members = interface_methods.into_iter().map(Member::Method).collect();

        self.push(
            identity_role(identity, IdentityPart::PrincipalMembers),
            &interface_file,
            interface,
        );
        self.push(
            identity_role(identity, IdentityPart::Principal),
            &file,
            declaration,
        );

        Ok(())
    }
}

// The schemes the kept operations read the identity through, sorted.
pub(crate) fn schemes_of(ir: &ContractIr, kept: &KeptForms, identity: &str) -> Vec<SchemeId> {
    let mut schemes: Vec<SchemeId> = Vec::new();

    for kept_operation in &kept.operations {
        let Some(operation) = ir.operations.get(kept_operation.index) else {
            continue;
        };
        let known = match &operation.access {
            Access::Identity(access) => Some((&access.identity, &access.schemes)),
            Access::Optional(access) => Some((&access.identity, &access.schemes)),
            _ => None,
        };

        let Some((read, access_schemes)) = known else {
            continue;
        };

        if read.as_str() != identity {
            continue;
        }

        for scheme in access_schemes {
            if !schemes.contains(scheme) {
                schemes.push(scheme.clone());
            }
        }
    }

    schemes.sort_by(|left, right| left.as_str().cmp(right.as_str()));

    schemes
}

fn identity_role(identity: &str, part: IdentityPart) -> DeclarationRole {
    DeclarationRole::Identity {
        identity: seampact_ir::IdentityId::new(identity.to_owned()),
        part,
    }
}

// The properties of the identity's principal schema, each with its place.
pub(crate) fn principal_properties<'ir>(
    ir: &'ir ContractIr,
    identity: &str,
) -> Vec<(&'ir Property, IrLocation)> {
    let principal = match ir.identities.get(identity) {
        Some(Identity::Credential(credential)) => &credential.principal,
        Some(Identity::Signed(signed)) => &signed.principal,
        _ => return Vec::new(),
    };
    let Principal::Schema(declared) = principal else {
        return Vec::new();
    };
    let Some(Schema::Object(schema)) = ir.schemas.get(declared.schema.as_str()) else {
        return Vec::new();
    };

    object_properties(schema, declared.schema.as_str())
}

fn object_properties<'ir>(
    schema: &'ir ObjectSchema,
    schema_id: &str,
) -> Vec<(&'ir Property, IrLocation)> {
    schema
        .properties
        .iter()
        .enumerate()
        .map(|(index, property)| {
            let at =
                IrLocation::schema_location(schema_id).below(&["properties", &index.to_string()]);

            (property, at)
        })
        .collect()
}
