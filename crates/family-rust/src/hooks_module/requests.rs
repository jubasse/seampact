//! What each hook is asked: a struct that borrows from the request.

use seampact_code_model::{RequirementName, is_nullable};
use seampact_ir::{
    FieldRight, Identity, Operation, Requirement, ResourceSubject, Right, RightSubject, Rule,
    Schema, SchemaId, Scope, ScopeId, TypeUse, ValueSource, ValueSourceIn,
};
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use super::HooksModule;
use crate::access_types::{Presence, ScopeUse, scope_ids};
use crate::rust_names::HookMethodNames;
use crate::rust_types::TEXT;
use crate::rust_writer::RustWriter;

/// The struct a hook is asked with.
pub(super) struct HookRequestText {
    /// What it asks, for its comment.
    question: String,
    fields: Vec<RequestField>,
    /// The type parameters: the app's value of each scope the struct holds.
    scope_values: Vec<String>,
}

struct RequestField {
    comment: String,
    name: String,
    type_text: String,
}

impl HookRequestText {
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
                    body.field(&field.name, &field.type_text);
                }
            },
        );
    }

    fn add(&mut self, name: &str, type_text: impl Into<String>, comment: &str) {
        self.fields.push(RequestField {
            comment: comment.to_owned(),
            name: name.to_owned(),
            type_text: type_text.into(),
        });
    }

    fn add_scopes(&mut self, scopes: &[ScopeUse<'_>]) {
        for scope in scopes {
            let value = &scope.names.type_name;

            self.add(
                &scope.names.field,
                scope.presence.wrap(format!("&'request {value}")),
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
    /// The object that holds the field the right guards.
    holder: Option<&'run SchemaId>,
    at: IrLocation,
}

impl<'run> HooksModule<'run> {
    fn request(&self, question: String) -> HookRequestText {
        let mut request = HookRequestText {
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

    pub(super) fn authenticate_request(&self, id: &str, identity: &Identity) -> HookRequestText {
        let mut request = self.request(format!("Who calls under the identity `{id}`?"));

        if matches!(identity, Identity::Signed(_)) {
            request.add(
                "raw_body",
                "&'request [u8]",
                "The bytes the signature vouches for.",
            );
        } else {
            request.add(
                "credentials",
                "&'request Credentials",
                "The credentials the request brings.",
            );
        }

        request
    }

    pub(super) fn resolve_request(
        &mut self,
        id: &str,
        scope: &Scope,
        operations: &[&'run Operation],
    ) -> HookRequestText {
        let at = IrLocation::root().below(&["scopes", id]);
        let mut request = self.request(format!("Which is the scope `{id}` of the path?"));

        self.refuse_scope_sources(id);
        request.add(
            "id",
            self.borrowed(&scope.id_schema, Presence::Always, &at.below(&["idSchema"])),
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
    ) -> HookRequestText {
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
                let type_text = self.subject_id(subject, &asks, &at);

                request.add("subject_id", type_text, "The id of the resource asked for.");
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
    ) -> HookRequestText {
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
            let schema_at = at.below(&["proof", "schema"]);
            let presence = Presence::always_if(!is_nullable(&proof.schema));

            request.add(
                "proof",
                self.borrowed(&proof.schema, presence, &schema_at),
                "The proof the caller sent, already checked against its own schema.",
            );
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
        request: &mut HookRequestText,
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

        let borrowed = format!("&'request {}", principal.type_text);

        request.add(
            "principal",
            principal.presence.wrap(borrowed),
            match principal.presence {
                Presence::Always => "The caller.",
                Presence::Sometimes => "The caller, none for a guest.",
            },
        );
    }

    fn add_params(
        &mut self,
        request: &mut HookRequestText,
        asked: &RequirementName<'_>,
        presence: Presence,
    ) {
        if let Some(params) = &asked.params {
            let type_text = self
                .types
                .schema_type(&params.schema, &params.location, self.refusals);

            request.add(
                "params",
                presence.wrap(format!("&'request {type_text}")),
                "The parameters the contract gives where it asks.",
            );
        }
    }

    fn add_resolved_scopes(&self, request: &mut HookRequestText, operations: &[&Operation]) {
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
                        holder: None,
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

    fn subject_id(
        &mut self,
        subject: &ResourceSubject,
        asks: &[RightAsk<'_>],
        at: &IrLocation,
    ) -> String {
        let mut is_always_there = true;

        for ask in asks {
            is_always_there &= self.has_subject(ask);
        }

        self.borrowed(
            &subject.id_schema,
            Presence::always_if(is_always_there),
            &at.below(&["subject", "idSchema"]),
        )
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
                    if !is_nullable(&input.schema) && self.has_member(&body.schema, name))
            }),
            ValueSourceIn::Principal => self
                .access
                .principal(&[operation], self.refusals)
                .is_some_and(|principal| {
                    principal.presence == Presence::Always
                        && principal
                            .schemas
                            .iter()
                            .all(|schema| self.has_member(schema, name))
                }),
            ValueSourceIn::HolderField => ask
                .holder
                .is_some_and(|holder| self.has_member(holder, name)),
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

    /// Whether every value of the schema `schema_id` has the member `name`.
    fn has_member(&self, schema_id: &SchemaId, name: &str) -> bool {
        match self.ir.schemas.get(schema_id.as_str()) {
            Some(Schema::Object(object)) => object.properties.iter().any(|property| {
                property.name == name
                    && !property.optional
                    && property.default.is_none()
                    && !is_nullable(&property.r#type)
            }),
            Some(Schema::Union(union)) => union
                .variants
                .iter()
                .all(|variant| self.has_member(&variant.schema, name)),
            Some(Schema::Map(_) | Schema::Unknown(_)) | None => false,
        }
    }

    /// The type of a value of `type_use` the request lends to a hook.
    fn borrowed(&mut self, type_use: &TypeUse, presence: Presence, at: &IrLocation) -> String {
        let plain = self.types.plain_type(type_use, at, self.refusals);
        let borrowed = match plain.as_str() {
            TEXT => "&'request str".to_owned(),
            "i64" | "f64" | "bool" => plain,
            _ => format!("&'request {plain}"),
        };

        presence.wrap(borrowed)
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
        holder: Some(&field_right.schema),
        at,
    }
}

fn is_required_param(params: &[seampact_ir::Param], name: &str) -> bool {
    params
        .iter()
        .any(|param| param.name == name && param.required)
}
