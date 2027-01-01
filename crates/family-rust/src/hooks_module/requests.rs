//! What each hook is asked: a struct that borrows from the request.

use seampact_code_model::{
    AccessPresence, RequirementName, asked_caller_presence, is_nullable, refuse_other_scopes,
    refuse_scope_sources, refuse_several_principals, right_asks, scope_ids, subject_presence,
};
use seampact_ir::{
    Identity, Operation, ProofPlacement, Requirement, Right, RightSubject, Rule, RuleProof, Scheme,
    SchemeId, Scope, SignatureVerify, TypeUse,
};
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use super::HooksModule;
use crate::access_types::PrincipalType;
use crate::access_types::{ScopeUse, optional_unless_always};
use crate::rust_names::HookMethodNames;
use crate::rust_types::TEXT;
use crate::rust_writer::RustWriter;

/// The type of a text a question borrows.
const BORROWED_TEXT: &str = "&'request str";

/// The struct a hook is asked with.
pub struct HookRequest {
    /// What it asks, for its comment.
    question: String,
    fields: Vec<HookRequestField>,
    /// The type parameters: the app's value of each scope the struct holds.
    scope_values: Vec<String>,
}

/// What a route has for a field of a question, as the text of a Rust expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookValue {
    /// The value itself, which the question borrows unless its field takes a copy.
    Owned(String),
    /// A reference to the value.
    Borrowed(String),
    /// An `Option` of the value.
    Optional(String),
}

/// A field of what a hook is asked with.
pub struct HookRequestField {
    comment: String,
    name: String,
    /// The type of its value.
    type_text: String,
    presence: AccessPresence,
}

impl HookRequestField {
    /// The name of the field.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the question always has its value.
    #[must_use]
    pub fn is_always_there(&self) -> bool {
        self.presence == AccessPresence::Always
    }

    /// Whether its value is a text the request lends.
    #[must_use]
    pub fn is_text(&self) -> bool {
        self.type_text == BORROWED_TEXT
    }

    /// The field's value, from what the operation has for it; none for a field every operation fills, without a value.
    #[must_use]
    pub fn value_of(&self, given: Option<&HookValue>) -> Option<String> {
        let is_lent = self.type_text.starts_with('&');
        let value = match given {
            Some(HookValue::Optional(value)) if self.type_text == BORROWED_TEXT => {
                return Some(format!("{value}.as_deref()"));
            }
            Some(HookValue::Optional(value)) if is_lent => {
                return Some(format!("{value}.as_ref()"));
            }
            Some(HookValue::Optional(value)) => return Some(value.clone()),
            Some(HookValue::Owned(value)) if is_lent => Some(format!("&{value}")),
            Some(HookValue::Owned(value) | HookValue::Borrowed(value)) => Some(value.clone()),
            None => None,
        };

        match (self.presence, value) {
            (AccessPresence::Always, value) => value,
            (AccessPresence::Sometimes, Some(value)) => Some(format!("Some({value})")),
            (AccessPresence::Sometimes, None) => Some("None".to_owned()),
        }
    }
}

impl HookRequest {
    /// The fields, in the order of the struct.
    #[must_use]
    pub fn fields(&self) -> &[HookRequestField] {
        &self.fields
    }

    /// The arguments of the type in the trait of the hooks.
    pub(super) fn arguments_in_trait(&self) -> Vec<String> {
        let values = self
            .scope_values
            .iter()
            .map(|value| format!("Self::{value}"));

        ["'_".to_owned()].into_iter().chain(values).collect()
    }

    pub(super) fn write(&self, writer: &mut RustWriter, names: &HookMethodNames) {
        let parameters: Vec<String> = ["'request".to_owned()]
            .into_iter()
            .chain(self.scope_values.iter().cloned())
            .collect();

        writer.blank_line();
        writer.line(&format!("/// {}", self.question));
        writer.generic_block(
            &format!("pub struct {}", names.request),
            &parameters,
            |body| {
                for field in &self.fields {
                    body.line(&format!("/// {}", field.comment));
                    body.field(
                        &field.name,
                        &optional_unless_always(field.presence, field.type_text.clone()),
                    );
                }
            },
        );
    }

    /// Adds a field every operation fills.
    fn add(&mut self, name: &str, type_text: impl Into<String>, comment: &str) {
        self.add_when(AccessPresence::Always, name, type_text, comment);
    }

    fn add_when(
        &mut self,
        presence: AccessPresence,
        name: &str,
        type_text: impl Into<String>,
        comment: &str,
    ) {
        self.fields.push(HookRequestField {
            comment: comment.to_owned(),
            name: name.to_owned(),
            type_text: type_text.into(),
            presence,
        });
    }

    fn add_scopes(&mut self, scopes: &[ScopeUse<'_>]) {
        for scope in scopes {
            let value = &scope.names.type_name;

            self.add_when(
                scope.presence,
                &scope.names.field,
                format!("&'request {value}"),
                match scope.presence {
                    AccessPresence::Always => "The app's value of the scope.",
                    AccessPresence::Sometimes => {
                        "The app's value of the scope, on an operation that has it."
                    }
                },
            );
            self.scope_values.push(value.clone());
        }
    }
}

impl<'run> HooksModule<'run> {
    fn request(&self, question: String) -> HookRequest {
        let mut request = HookRequest {
            question,
            fields: Vec::new(),
            scope_values: Vec::new(),
        };

        request.add(
            "operation",
            "&'static str",
            "The id of the operation called.",
        );
        request.add(
            "request",
            format!("&'request {}<'request>", self.request_view),
            "The request as it came.",
        );

        request
    }

    pub(super) fn authenticate_request(&mut self, id: &str, identity: &Identity) -> HookRequest {
        let mut request = self.request(format!("Who calls under the identity `{id}`?"));

        if let Identity::Signed(signed) = identity {
            let comment = self.raw_body_comment(id, &signed.signed);

            request.add("raw_body", "&'request [u8]", &comment);
        } else {
            request.add(
                "credentials",
                "&'request Credentials",
                "The credentials the request brings.",
            );
        }

        request
    }

    /// The comment of the raw body of the identity `id`. The hook is given no parsed field of the signature yet, so
    /// it says what the app checks.
    fn raw_body_comment(&mut self, id: &str, scheme_id: &SchemeId) -> String {
        let vouched = "The bytes the signature vouches for.";
        let Some(Scheme::Signature(scheme)) = self.ir.schemes.get(scheme_id.as_str()) else {
            self.refusals.inconsistent(
                "scheme.unresolved",
                &format!("The signature scheme '{scheme_id}' is not declared"),
                &IrLocation::root().below(&["identities", id, "signed"]),
            );

            return vouched.to_owned();
        };

        match &scheme.signature {
            SignatureVerify::Template(template) => {
                let header = scheme
                    .name
                    .as_ref()
                    .map(|name| format!(" of header `{}`", name.to_lowercase()))
                    .unwrap_or_default();
                let tolerance = template.tolerance_ms.map_or_else(
                    || "no timestamp tolerance".to_owned(),
                    |milliseconds| format!("a timestamp tolerance of {milliseconds} ms"),
                );

                format!(
                    "{vouched} The app parses and checks the signature{header}, encoded in {}, with {tolerance}.",
                    template.encoding.as_str()
                )
            }
            SignatureVerify::Application(_) => vouched.to_owned(),
            SignatureVerify::Unknown(unknown) => {
                let at = IrLocation::root().below(&["schemes", scheme_id.as_str(), "signature"]);

                self.refusals
                    .unknown_value(&at.below(&["verify"]), unknown.tag());

                vouched.to_owned()
            }
        }
    }

    pub(super) fn resolve_request(
        &mut self,
        id: &str,
        scope: &Scope,
        operations: &[&'run Operation],
    ) -> HookRequest {
        let at = IrLocation::root().below(&["scopes", id]);
        let mut request = self.request(format!("Which is the scope `{id}` of the path?"));

        refuse_scope_sources(self.ir, id, self.refusals);
        request.add(
            "id",
            self.borrowed(&scope.id_schema, &at.below(&["idSchema"])),
            "The id in the path, already checked.",
        );
        self.add_principal(&mut request, "scope", id, operations, &at);

        let earlier: Vec<Vec<&str>> = operations
            .iter()
            .map(|operation| {
                let ids = scope_ids(operation);

                ids.into_iter().take_while(|each| *each != id).collect()
            })
            .collect();

        request.add_scopes(&self.access.scopes(&earlier));

        request
    }

    pub(super) fn right_request(
        &mut self,
        asked: &RequirementName<'run>,
        right: &'run Right,
    ) -> HookRequest {
        let id = asked.name.as_str();
        let at = IrLocation::root().below(&["rights", id]);
        let asks = right_asks(self.ir, id);
        let mut request = self.request(format!("Does the caller have the right `{id}`?"));

        let caller = self.access.principal(&asked.operations, self.refusals);
        let asked_caller = caller.map(|caller| PrincipalType {
            presence: asked_caller_presence(self.ir, &asks),
            ..caller
        });

        self.add_caller(&mut request, "right", id, asked_caller, &at);

        let has_params = AccessPresence::always_if(asks.iter().all(|ask| ask.has_params));

        self.add_params(&mut request, asked, has_params);

        match &right.subject {
            RightSubject::NoSubject(_) => {}
            RightSubject::Scope(subject) => {
                refuse_other_scopes(&subject.scope, &asks, self.refusals);
            }
            RightSubject::Resource(subject) => {
                let presence = subject_presence(self.ir, &asks, self.refusals);
                let type_text =
                    self.borrowed(&subject.id_schema, &at.below(&["subject", "idSchema"]));

                request.add_when(
                    presence,
                    "subject_id",
                    type_text,
                    "The id of the resource asked for.",
                );
            }
            RightSubject::Unknown(unknown) => self
                .refusals
                .unknown_value(&at.below(&["subject", "kind"]), unknown.tag()),
        }

        self.add_resolved_scopes(&mut request, &asked.operations);
        request.add(
            "purpose",
            "Purpose",
            "Whether the operation asks, or one of its fields.",
        );

        request
    }

    pub(super) fn rule_request(
        &mut self,
        asked: &RequirementName<'run>,
        rule: &Rule,
    ) -> HookRequest {
        let id = asked.name.as_str();
        let at = IrLocation::root().below(&["rules", id]);
        let has_params = AccessPresence::always_if(
            asked
                .operations
                .iter()
                .flat_map(|operation| &operation.requires)
                .all(|requirement| match requirement {
                    Requirement::Rule(rule) => rule.rule.as_str() != id || rule.params.is_some(),
                    Requirement::Right(_) | Requirement::Unknown(_) => true,
                }),
        );
        let mut request = self.request(format!("Does the request meet the rule `{id}`?"));

        self.add_principal(&mut request, "rule", id, &asked.operations, &at);
        self.add_params(&mut request, asked, has_params);

        if let Some(proof) = &rule.proof {
            self.add_proof(&mut request, proof, &at.below(&["proof"]));
        }

        if rule.takes_bucket {
            request.add(
                "bucket",
                "&'request ThrottleBucket",
                "The bucket to count the request in.",
            );
        }

        self.add_resolved_scopes(&mut request, &asked.operations);

        request
    }

    fn add_principal(
        &mut self,
        request: &mut HookRequest,
        kind: &str,
        id: &str,
        operations: &[&Operation],
        at: &IrLocation,
    ) {
        let principal = self.access.principal(operations, self.refusals);

        self.add_caller(request, kind, id, principal, at);
    }

    fn add_caller(
        &mut self,
        request: &mut HookRequest,
        kind: &str,
        id: &str,
        principal: Option<PrincipalType>,
        at: &IrLocation,
    ) {
        let Some(principal) = principal else {
            return;
        };

        refuse_several_principals(&principal.schemas, kind, id, at, self.refusals);

        request.add_when(
            principal.presence,
            "principal",
            format!("&'request {}", principal.type_text),
            match principal.presence {
                AccessPresence::Always => "The caller.",
                AccessPresence::Sometimes => "The caller, none for a guest.",
            },
        );
    }

    /// Adds the proof a rule reads from the body; no route reads one from another place.
    fn add_proof(&mut self, request: &mut HookRequest, proof: &RuleProof, at: &IrLocation) {
        match &proof.r#in {
            ProofPlacement::Body => {
                let presence = AccessPresence::always_if(!is_nullable(&proof.schema));

                request.add_when(
                    presence,
                    "proof",
                    self.borrowed(&proof.schema, &at.below(&["schema"])),
                    "The proof the caller sent, already checked against its own schema.",
                );
            }
            ProofPlacement::Header => self.refusals.waiting(
                "rule.proof.placement",
                &format!("A rule proof in '{}'", proof.r#in),
                &at.below(&["in"]),
                Delivery::AfterOneZero,
            ),
            ProofPlacement::Unknown(unknown) => self
                .refusals
                .unknown_value(&at.below(&["in"]), unknown.as_str()),
        }
    }

    fn add_params(
        &mut self,
        request: &mut HookRequest,
        asked: &RequirementName<'_>,
        presence: AccessPresence,
    ) {
        if let Some(params) = &asked.params {
            let type_text = self
                .types
                .schema_type(&params.schema, &params.location, self.refusals);

            request.add_when(
                presence,
                "params",
                format!("&'request {type_text}"),
                "The parameters the contract gives where it asks.",
            );
        }
    }

    fn add_resolved_scopes(&self, request: &mut HookRequest, operations: &[&Operation]) {
        let resolved: Vec<Vec<&str>> = operations.iter().copied().map(scope_ids).collect();

        request.add_scopes(&self.access.scopes(&resolved));
    }

    /// The type of a value of `type_use` the request lends to a hook.
    fn borrowed(&mut self, type_use: &TypeUse, at: &IrLocation) -> String {
        let plain = self.types.plain_type(type_use, at, self.refusals);

        match plain.as_str() {
            TEXT => BORROWED_TEXT.to_owned(),
            "i64" | "f64" | "bool" => plain,
            _ => format!("&'request {plain}"),
        }
    }
}
