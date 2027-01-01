//! What each hook is asked: a struct that borrows from the request.

use seampact_code_model::{RequirementName, is_nullable};
use seampact_ir::{
    FieldRight, Identity, Operation, ProofPlacement, Requirement, Right, RightSubject, Rule,
    RuleProof, Schema, Scheme, SchemeId, Scope, ScopeId, SignatureVerify, TypeUse, ValueSource,
    ValueSourceIn,
};
use seampact_json::pointer_segments;
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use super::HooksModule;
use crate::access_types::{Presence, ScopeUse, scope_ids};
use crate::rust_names::HookMethodNames;
use crate::rust_types::TEXT;
use crate::rust_writer::RustWriter;

/// The type of a text a question borrows.
const BORROWED_TEXT: &str = "&'request str";

/// The segment of a field pointer that stands for each item of a list or each value of a map.
pub const EACH_VALUE: &str = "*";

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
    presence: Presence,
}

impl HookRequestField {
    /// The name of the field.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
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
            (Presence::Always, value) => value,
            (Presence::Sometimes, Some(value)) => Some(format!("Some({value})")),
            (Presence::Sometimes, None) => Some("None".to_owned()),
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
                    body.field(&field.name, &field.presence.wrap(field.type_text.clone()));
                }
            },
        );
    }

    /// Adds a field every operation fills.
    fn add(&mut self, name: &str, type_text: impl Into<String>, comment: &str) {
        self.add_when(Presence::Always, name, type_text, comment);
    }

    fn add_when(
        &mut self,
        presence: Presence,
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
                    Presence::Always => "The app's value of the scope.",
                    Presence::Sometimes => {
                        "The app's value of the scope, on an operation that has it."
                    }
                },
            );
            self.scope_values.push(value.clone());
        }
    }
}

/// One ask of a right by an operation.
struct RightAsk<'run> {
    operation: &'run Operation,
    source: Option<&'run ValueSource>,
    has_params: bool,
    /// The field the right guards, when it guards one.
    field_right: Option<&'run FieldRight>,
    at: IrLocation,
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

        self.refuse_scope_sources(id);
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

    /// Refuses each id of the scope `id` that is not in the path.
    fn refuse_scope_sources(&mut self, id: &str) {
        for (operation_index, operation) in self.ir.operations.iter().enumerate() {
            let at = IrLocation::operation_location(operation_index, operation.id.clone());

            for (index, scope) in operation.scopes.iter().enumerate() {
                if scope.scope.as_str() == id && scope.source.r#in != ValueSourceIn::Path {
                    self.refusals.waiting(
                        "scope.source",
                        &format!("A scope id read from '{}'", scope.source.r#in),
                        &at.below_index("scopes", index).below(&["source"]),
                        Delivery::AfterOneZero,
                    );
                }
            }
        }
    }

    pub(super) fn right_request(
        &mut self,
        asked: &RequirementName<'run>,
        right: &'run Right,
    ) -> HookRequest {
        let id = asked.name.as_str();
        let at = IrLocation::root().below(&["rights", id]);
        let asks = self.right_asks(id);
        let mut request = self.request(format!("Does the caller have the right `{id}`?"));

        self.add_principal(&mut request, "right", id, &asked.operations, &at);

        let has_params = Presence::always_if(asks.iter().all(|ask| ask.has_params));

        self.add_params(&mut request, asked, has_params);

        match &right.subject {
            RightSubject::NoSubject(_) => {}
            RightSubject::Scope(subject) => self.refuse_other_scopes(&subject.scope, &asks),
            RightSubject::Resource(subject) => {
                let presence = self.subject_presence(&asks);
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
        let has_params = Presence::always_if(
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
        let Some(principal) = self.access.principal(operations, self.refusals) else {
            return;
        };

        if principal.schemas.len() > 1 {
            self.refusals.waiting(
                &format!("{kind}.principals"),
                &format!("The {kind} '{id}', which callers of different principals ask,"),
                at,
                Delivery::Consumer,
            );
        }

        request.add_when(
            principal.presence,
            "principal",
            format!("&'request {}", principal.type_text),
            match principal.presence {
                Presence::Always => "The caller.",
                Presence::Sometimes => "The caller, none for a guest.",
            },
        );
    }

    /// Adds the proof a rule reads from the body; no route reads one from another place.
    fn add_proof(&mut self, request: &mut HookRequest, proof: &RuleProof, at: &IrLocation) {
        match &proof.r#in {
            ProofPlacement::Body => {
                let presence = Presence::always_if(!is_nullable(&proof.schema));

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
        presence: Presence,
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

    fn right_asks(&self, id: &str) -> Vec<RightAsk<'run>> {
        let mut asks = Vec::new();

        for (index, operation) in self.ir.operations.iter().enumerate() {
            let at = IrLocation::operation_location(index, operation.id.clone());

            for (index, requirement) in operation.requires.iter().enumerate() {
                if let Requirement::Right(right) = requirement
                    && right.right.as_str() == id
                {
                    asks.push(RightAsk {
                        operation,
                        source: right.subject.as_ref().map(|subject| &subject.source),
                        has_params: right.params.is_some(),
                        field_right: None,
                        at: at.below_index("requires", index),
                    });
                }
            }

            for (index, field_right) in operation.field_rights.iter().enumerate() {
                if field_right.right.as_str() == id {
                    asks.push(field_right_ask(
                        operation,
                        field_right,
                        at.below_index("fieldRights", index),
                    ));
                }
            }
        }

        asks
    }

    /// Refuses each ask whose subject is not the resolved scope the request holds.
    fn refuse_other_scopes(&mut self, scope_id: &ScopeId, asks: &[RightAsk<'_>]) {
        for ask in asks {
            let is_resolved_scope = ask.source.is_some_and(|source| {
                source.r#in == ValueSourceIn::Scope
                    && source.name.as_deref() == Some(scope_id.as_str())
            });

            if !is_resolved_scope {
                self.refusals.waiting(
                    "right.subject.source",
                    &format!("A right on the scope '{scope_id}' asked of another value"),
                    &ask.at.below(&["subject", "source"]),
                    Delivery::Consumer,
                );
            }
        }
    }

    /// Whether each of `asks` has the id of its subject.
    fn subject_presence(&mut self, asks: &[RightAsk<'_>]) -> Presence {
        let mut is_always_there = true;

        for ask in asks {
            is_always_there &= self.has_subject(ask);
        }

        Presence::always_if(is_always_there)
    }

    /// Whether each request that brings `ask` has the id of its subject.
    fn has_subject(&mut self, ask: &RightAsk<'_>) -> bool {
        let Some(source) = ask.source else {
            return false;
        };
        let operation = ask.operation;
        let name = source.name.as_deref().unwrap_or_default();
        let source_at = ask.at.below(&["subject", "source", "in"]);

        match &source.r#in {
            ValueSourceIn::Path | ValueSourceIn::Scope => true,
            ValueSourceIn::Query => is_required_param(&operation.params.query, name),
            ValueSourceIn::Header => is_required_param(&operation.params.header, name),
            ValueSourceIn::Body => operation.input.as_ref().is_some_and(|input| {
                matches!(&input.schema, TypeUse::Ref(body)
                    if !is_nullable(&input.schema) && self.has_member(body.schema.as_str(), name))
            }),
            ValueSourceIn::Principal => self
                .access
                .principal(&[operation], self.refusals)
                .is_some_and(|principal| {
                    principal.presence == Presence::Always
                        && principal
                            .schemas
                            .iter()
                            .all(|schema| self.has_member(schema.as_str(), name))
                }),
            ValueSourceIn::HolderField => ask
                .field_right
                .is_some_and(|field_right| self.has_holder_member(field_right, name)),
            ValueSourceIn::Host
            | ValueSourceIn::Subdomain
            | ValueSourceIn::Address
            | ValueSourceIn::Resolver => {
                self.refusals.waiting(
                    "right.subject.source",
                    &format!("The subject of a right read from '{}'", source.r#in),
                    &source_at,
                    Delivery::Consumer,
                );

                false
            }
            ValueSourceIn::Unknown(unknown) => {
                self.refusals.unknown_value(&source_at, unknown.as_str());

                false
            }
        }
    }

    /// Whether every object that holds the field of `field_right` has the member `name`.
    fn has_holder_member(&self, field_right: &FieldRight, name: &str) -> bool {
        pointer_segments(&field_right.pointer).is_some_and(|segments| {
            self.every_holder_has(field_right.schema.as_str(), &segments, name)
        })
    }

    /// Whether every object in a value of the schema `schema_id` that holds the field `segments` lead to has the member
    /// `name`.
    fn every_holder_has(&self, schema_id: &str, segments: &[String], name: &str) -> bool {
        let Some((segment, rest)) = segments.split_first() else {
            return false;
        };

        match self.ir.schemas.get(schema_id) {
            Some(Schema::Object(_)) if rest.is_empty() => self.has_member(schema_id, name),
            Some(Schema::Object(object)) => object
                .properties
                .iter()
                .find(|property| property.name == *segment)
                .is_some_and(|property| self.every_held_has(&property.r#type, rest, name)),
            Some(Schema::Map(map)) => {
                segment == EACH_VALUE && self.every_held_has(&map.values, rest, name)
            }
            Some(Schema::Union(union)) => union
                .variants
                .iter()
                .all(|variant| self.every_holder_has(variant.schema.as_str(), segments, name)),
            Some(Schema::Unknown(_)) | None => false,
        }
    }

    /// The same for a value of `type_use`, in which `*` stands for each item of a list.
    fn every_held_has(&self, type_use: &TypeUse, segments: &[String], name: &str) -> bool {
        match type_use {
            TypeUse::Array(list) => segments.split_first().is_some_and(|(segment, rest)| {
                segment == EACH_VALUE && self.every_held_has(&list.items, rest, name)
            }),
            TypeUse::Ref(held) => self.every_holder_has(held.schema.as_str(), segments, name),
            TypeUse::Scalar(_)
            | TypeUse::Enum(_)
            | TypeUse::Opaque(_)
            | TypeUse::File(_)
            | TypeUse::Unknown(_) => false,
        }
    }

    /// Whether every value of the schema `schema_id` has the member `name`.
    fn has_member(&self, schema_id: &str, name: &str) -> bool {
        match self.ir.schemas.get(schema_id) {
            Some(Schema::Object(object)) => object.properties.iter().any(|property| {
                property.name == name
                    && !property.optional
                    && property.default.is_none()
                    && !is_nullable(&property.r#type)
            }),
            Some(Schema::Union(union)) => union
                .variants
                .iter()
                .all(|variant| self.has_member(variant.schema.as_str(), name)),
            Some(Schema::Map(_) | Schema::Unknown(_)) | None => false,
        }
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

fn field_right_ask<'run>(
    operation: &'run Operation,
    field_right: &'run FieldRight,
    at: IrLocation,
) -> RightAsk<'run> {
    RightAsk {
        operation,
        source: field_right.subject.as_ref().map(|subject| &subject.source),
        has_params: field_right.params.is_some(),
        field_right: Some(field_right),
        at,
    }
}

fn is_required_param(params: &[seampact_ir::Param], name: &str) -> bool {
    params
        .iter()
        .any(|param| param.name == name && param.required)
}
