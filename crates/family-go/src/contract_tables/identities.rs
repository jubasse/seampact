//! The value of the identity an operation reads: the credentials it accepts and the CSRF header it
//! asks of a cookie.

use seampact_code_model::principal_schema;
use seampact_ir::{Access, Csrf, Identity, IdentityId, Operation, Scheme, SchemeId};
use seampact_plan::refusal_code::{IDENTITY_UNDECLARED, SCHEME_UNRESOLVED};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::ContractTables;
use crate::go_literal::string_literal;
use crate::go_value::{keyed_value, one_line_value, one_per_line};

impl ContractTables<'_, '_> {
    /// The `seampact.IdentityContract` of `operation`; none for one that reads no identity, or one
    /// refused.
    pub(super) fn identity_contract(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Option<String> {
        let (identity, schemes) = match &operation.access {
            Access::Identity(access) => (&access.identity, &access.schemes),
            Access::Optional(access) => (&access.identity, &access.schemes),
            // An unknown access is refused where the operations are written.
            Access::Public(_) | Access::Unknown(_) => return None,
        };
        let sources = self.credential_sources(identity, schemes, &at.below(&["access"]))?;
        let mut entries = vec![("ID".to_owned(), string_literal(identity.as_str()))];

        // A principal of several variants is refused where the operations are written.
        if let Some(schema) = principal_schema(self.ir, identity) {
            entries.push((
                "PrincipalSchema".to_owned(),
                string_literal(schema.as_str()),
            ));
        }

        if !sources.is_empty() {
            entries.push((
                "Sources".to_owned(),
                one_per_line("[]seampact.CredentialSource{", &sources, "}"),
            ));
        }

        match &operation.csrf {
            Some(Csrf::Derived(csrf)) => {
                entries.push(("CSRFHeader".to_owned(), string_literal(&csrf.header)));
            }
            Some(Csrf::Unknown(unknown)) => self
                .refusals
                .unknown_value(&at.below(&["csrf", "kind"]), unknown.tag()),
            Some(Csrf::Exempt(_)) | None => {}
        }

        Some(keyed_value("seampact.IdentityContract", &entries))
    }

    /// A source per scheme; a signed identity has none, since its signature covers the body.
    fn credential_sources(
        &mut self,
        identity: &IdentityId,
        schemes: &[SchemeId],
        at: &IrLocation,
    ) -> Option<Vec<String>> {
        match self.ir.identities.get(identity.as_str()) {
            Some(Identity::Credential(_)) => Some(
                schemes
                    .iter()
                    .filter_map(|scheme| self.credential_source(scheme, at))
                    .collect(),
            ),
            Some(Identity::Signed(_)) => Some(Vec::new()),
            Some(Identity::Unknown(unknown)) => {
                let kind_at = IrLocation::root().below(&["identities", identity.as_str(), "kind"]);

                self.refusals.unknown_value(&kind_at, unknown.tag());

                None
            }
            None => {
                self.refusals.inconsistent(
                    IDENTITY_UNDECLARED,
                    &format!("The identity '{identity}' is not declared"),
                    &at.below(&["identity"]),
                );

                None
            }
        }
    }

    fn credential_source(&mut self, scheme_id: &SchemeId, at: &IrLocation) -> Option<String> {
        let (place, name, not_generated) = match self.ir.schemes.get(scheme_id.as_str()) {
            Some(Scheme::Bearer(_)) => (None, None, None),
            Some(Scheme::Cookie(scheme)) => (
                Some("seampact.CredentialInCookie"),
                Some(scheme.name.clone()),
                None,
            ),
            Some(Scheme::Header(scheme)) => (
                Some("seampact.CredentialInHeader"),
                Some(scheme.name.to_lowercase()),
                None,
            ),
            Some(Scheme::Query(_)) => (None, None, Some((NotGeneratedForm::SchemeQuery, "query"))),
            Some(Scheme::Basic(_)) => (None, None, Some((NotGeneratedForm::SchemeBasic, "basic"))),
            Some(Scheme::Signature(_)) => (
                None,
                None,
                Some((NotGeneratedForm::SchemeSignature, "signature")),
            ),
            None | Some(Scheme::Unknown(_)) => {
                self.refusals.inconsistent(
                    SCHEME_UNRESOLVED,
                    &format!("The scheme '{scheme_id}' is not declared or not known"),
                    at,
                );

                return None;
            }
        };

        if let Some((form, kind)) = not_generated {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    form,
                    &format!("A '{kind}' credential scheme"),
                    at,
                )]);

            return None;
        }

        let mut entries = vec![("Scheme".to_owned(), string_literal(scheme_id.as_str()))];

        // The runtime's zero value is the bearer token, which has no name.
        if let Some(place) = place {
            entries.push(("Place".to_owned(), place.to_owned()));
        }

        if let Some(name) = name {
            entries.push(("Name".to_owned(), string_literal(&name)));
        }

        Some(one_line_value("", &entries))
    }
}
