//! Who calls an operation, and how its retries are kept safe.

use seampact_code_model::principal_schema;
use seampact_ir::{
    Access, Csrf, HttpMethod, Idempotency, IdempotencyEnforcement, Identity, Operation, Scheme,
};
use seampact_plan::headers::fingerprint_header_names;
use seampact_plan::refusal_code;
use seampact_plan::server_forms::Delivery;
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::requests::is_one_text;
use super::templates::text_value;
use super::{Addition, ContractModule, Table};
use crate::rust_expression::Expression;

impl ContractModule<'_> {
    /// Writes the identity `operation` authenticates, if any. A signed one has no credential: its hook reads the body.
    pub(super) fn identity(&mut self, operation: &Operation, prefix: &str, at: &IrLocation) {
        let access_at = at.below(&["access"]);
        let (identity, schemes) = match &operation.access {
            Access::Public(_) => return,
            Access::Identity(access) => (&access.identity, &access.schemes),
            Access::Optional(access) => (&access.identity, &access.schemes),
            Access::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&access_at.below(&["kind"]), unknown.tag());

                return;
            }
        };
        let is_signed = match self.ir.identities.get(identity.as_str()) {
            Some(Identity::Signed(_)) => true,
            Some(Identity::Credential(_)) => false,
            None | Some(Identity::Unknown(_)) => {
                self.refusals.inconsistent(
                    refusal_code::IDENTITY_UNDECLARED,
                    &format!("The identity '{identity}' is not declared or not known"),
                    &access_at,
                );

                return;
            }
        };
        // A principal of several variants is refused with the operation's context.
        let Some(schema) = principal_schema(self.ir, identity) else {
            return;
        };
        let mut sources = Vec::new();

        if !is_signed {
            for (index, scheme) in schemes.iter().enumerate() {
                let scheme_at = access_at.below_index("schemes", index);

                sources.extend(self.credential_source(scheme.as_str(), &scheme_at));
            }
        }

        let additions = self
            .csrf_header(operation, at)
            .map(|name| Addition {
                method: "with_csrf_header",
                argument: text_value(&name),
            })
            .into_iter()
            .collect();

        self.table(&Table {
            name: format!("{prefix}_IDENTITY"),
            type_name: "IdentityContract",
            variable: "identity",
            value: Expression::call(
                "IdentityContract::new",
                vec![
                    text_value(identity.as_str()),
                    text_value(schema.as_str()),
                    Expression::borrowed_array(sources),
                ],
            ),
            additions,
        });
    }

    fn csrf_header(&mut self, operation: &Operation, at: &IrLocation) -> Option<String> {
        match operation.csrf.as_ref()? {
            Csrf::Derived(csrf) => Some(csrf.header.to_lowercase()),
            Csrf::Exempt(_) => None,
            Csrf::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["csrf", "kind"]), unknown.tag());

                None
            }
        }
    }

    fn credential_source(&mut self, id: &str, at: &IrLocation) -> Option<Expression> {
        let (form, kind) = match self.ir.schemes.get(id) {
            Some(Scheme::Bearer(_)) => {
                return Some(source(id, Expression::text("CredentialLocation::Bearer")));
            }
            Some(Scheme::Cookie(cookie)) => {
                let name = text_value(&cookie.name);

                return Some(source(
                    id,
                    Expression::call("CredentialLocation::Cookie", vec![name]),
                ));
            }
            Some(Scheme::Header(header)) => {
                let name = text_value(&header.name.to_lowercase());

                return Some(source(
                    id,
                    Expression::call("CredentialLocation::Header", vec![name]),
                ));
            }
            Some(Scheme::Query(_)) => (NotGeneratedForm::SchemeQuery, "query"),
            Some(Scheme::Basic(_)) => (NotGeneratedForm::SchemeBasic, "basic"),
            Some(Scheme::Signature(_)) => (NotGeneratedForm::SchemeSignature, "signature"),
            None | Some(Scheme::Unknown(_)) => {
                self.refusals.inconsistent(
                    "scheme.unresolved",
                    &format!("The scheme '{id}' is not declared or not known"),
                    at,
                );

                return None;
            }
        };

        self.refusals
            .add_at_free_places(vec![refuse_not_generated_yet(
                form,
                &format!("A '{kind}' credential scheme"),
                at,
            )]);

        None
    }

    /// Writes how the retries of `operation` are kept safe, if they are.
    pub(super) fn idempotency(&mut self, operation: &Operation, prefix: &str, at: &IrLocation) {
        let idempotency_at = at.below(&["idempotency"]);
        let derived = match &operation.idempotency {
            None | Some(Idempotency::Exempt(_)) => return,
            Some(Idempotency::Derived(derived)) => derived,
            Some(Idempotency::Unknown(unknown)) => {
                self.refusals
                    .unknown_value(&idempotency_at.below(&["kind"]), unknown.tag());

                return;
            }
        };

        if derived.enforce != IdempotencyEnforcement::Boundary {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::IdempotencyEnforce,
                    &format!("Idempotency enforced by '{}'", derived.enforce.as_str()),
                    &idempotency_at,
                )]);

            return;
        }

        self.refuse_key_header(
            operation,
            &derived.header,
            &idempotency_at.below(&["header"]),
        );

        let method = match &operation.method {
            HttpMethod::Get => "Method::Get",
            HttpMethod::Post => "Method::Post",
            HttpMethod::Put => "Method::Put",
            HttpMethod::Patch => "Method::Patch",
            HttpMethod::Delete => "Method::Delete",
            HttpMethod::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["method"]), unknown.as_str());

                return;
            }
        };
        let lifetime = Expression::text(derived.lifetime_ms.to_string());
        let counted: Vec<Expression> = fingerprint_header_names(&operation.params.header)
            .iter()
            .map(|name| text_value(name))
            .collect();
        let mut additions = Vec::new();

        if !counted.is_empty() {
            additions.push(Addition {
                method: "with_counted_headers",
                argument: Expression::borrowed_array(counted),
            });
        }

        self.table(&Table {
            name: format!("{prefix}_IDEMPOTENCY"),
            type_name: "IdempotencyContract",
            variable: "idempotency",
            value: Expression::call(
                "IdempotencyContract::new",
                vec![
                    Expression::text(format!("&{prefix}_OPERATION")),
                    Expression::text(method),
                    text_value(&format!("{}{}", self.mount, operation.path)),
                    text_value(&derived.header.to_lowercase()),
                    text_value(&derived.replay_header),
                    Expression::call("Duration::from_millis", vec![lifetime]),
                ],
            ),
            additions,
        });
    }

    /// Refuses the header of a key the runtime could not read as one text: it would run every retry again.
    fn refuse_key_header(&mut self, operation: &Operation, name: &str, at: &IrLocation) {
        let declared = operation
            .params
            .header
            .iter()
            .find(|param| param.name.eq_ignore_ascii_case(name));

        match declared {
            None => self.refusals.inconsistent(
                "idempotency.header.missing",
                &format!("The idempotency key header '{name}' is no header of the operation"),
                at,
            ),
            Some(param) if !is_one_text(&param.r#type) => self.refusals.waiting(
                "idempotency.header.type",
                &format!("An idempotency key header '{name}' that is not one text"),
                at,
                Delivery::Consumer,
            ),
            Some(_) => {}
        }
    }
}

fn source(scheme: &str, location: Expression) -> Expression {
    Expression::call("CredentialSource::new", vec![text_value(scheme), location])
}
