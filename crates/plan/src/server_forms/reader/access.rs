//! The access forms of an operation: its identity and credential schemes, the requirements it
//! asks, the rights, rules and scopes they name, and the throttle buckets.

use seampact_ir::{
    Access, BucketId, Extensions, Identity, IdentityId, Operation, Principal, ProofPlacement,
    Requirement, RuleRequirement, Schema, SchemaId, Scheme, SchemeId, SchemeKey, SignatureVerify,
    TypeUse, ValueSourceIn,
};
use seampact_target::IrLocation;

use crate::refusal_code::{BUCKET_UNDECLARED, IDENTITY_UNDECLARED};
use crate::server_forms::reader::KeptFormsReader;
use crate::server_forms::{Delivery, PendingForm, PrincipalReading};

/// The sources a throttle bucket's key may read.
const BUCKET_KEY_SOURCES: [ValueSourceIn; 3] = [
    ValueSourceIn::Path,
    ValueSourceIn::Scope,
    ValueSourceIn::Principal,
];

/// A signature scheme the IR does not declare; the code `family-node-server` lists too.
const SCHEME_UNRESOLVED: &str = "scheme.unresolved";

/// The declaration a requirement names, which holds the params schema and the extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequirementKind {
    Right,
    Rule,
}

impl RequirementKind {
    const fn singular(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Rule => "rule",
        }
    }

    const fn member(self) -> &'static str {
        match self {
            Self::Right => "rights",
            Self::Rule => "rules",
        }
    }
}

impl KeptFormsReader<'_> {
    pub(super) fn read_access(&mut self, operation: &Operation, at: &IrLocation) {
        let (identity_id, scheme_ids) = match &operation.access {
            Access::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["access", "kind"]), unknown.tag());

                return;
            }
            Access::Public(_) => return,
            Access::Identity(access) => (&access.identity, &access.schemes),
            Access::Optional(access) => (&access.identity, &access.schemes),
        };
        let access_at = at.below(&["access"]);

        self.read_identity(identity_id, &access_at);
        self.read_credential_schemes(scheme_ids, &access_at);
    }

    // The query and HTTP Basic schemes no PHP boundary reads a credential from, refused as the
    // Node servers do.
    fn read_credential_schemes(&mut self, scheme_ids: &[SchemeId], at: &IrLocation) {
        let ir = self.ir;

        for scheme_id in scheme_ids {
            let scheme = ir.schemes.get(scheme_id.as_str());

            if let Some(scheme @ (Scheme::Query(_) | Scheme::Basic(_))) = scheme {
                let kind = scheme.tag();

                self.refusals.waiting(
                    &format!("scheme.{kind}"),
                    &format!("A '{kind}' credential scheme"),
                    at,
                    Delivery::Consumer,
                );
            }
        }
    }

    fn read_identity(&mut self, identity_id: &IdentityId, at: &IrLocation) {
        let ir = self.ir;
        let identity = ir.identities.get(identity_id.as_str());
        let identity_at = IrLocation::root().below(&["identities", identity_id.as_str()]);

        if matches!(identity, Some(Identity::Signed(_))) {
            self.pending(
                PendingForm::SignedAccess,
                "access.signed",
                &format!("A route signed by identity '{identity_id}'"),
                at,
            );
        }

        if !self.identities.insert(identity_id.clone()) {
            return;
        }

        let Some(identity) = identity else {
            self.refusals.inconsistent(
                IDENTITY_UNDECLARED,
                &format!("The identity '{identity_id}' is not declared"),
                &at.below(&["identity"]),
            );

            return;
        };

        let principal = match identity {
            Identity::Credential(credential) => &credential.principal,
            Identity::Signed(signed) => {
                self.read_signature_scheme(&signed.signed, &identity_at.below(&["signed"]));

                &signed.principal
            }
            Identity::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&identity_at.below(&["kind"]), unknown.tag());

                return;
            }
        };

        match principal {
            Principal::Schema(schema) => self.read_principal(&schema.schema, &identity_at),
            Principal::Variants(_) | Principal::Unknown(_) => self.refusals.waiting(
                "principal.variants",
                "A principal of several variants",
                &identity_at.below(&["principal"]),
                Delivery::AfterOneZero,
            ),
        }
    }

    fn read_principal(&mut self, schema_id: &SchemaId, identity_at: &IrLocation) {
        match self.reading.principals {
            PrincipalReading::Enums | PrincipalReading::EnumsAndDefaults => {
                self.read_principal_members(schema_id);
            }
            PrincipalReading::Schema { .. } => {
                self.in_principal = true;
                self.read_ref(schema_id, None, &identity_at.below(&["principal"]));
                self.in_principal = false;
            }
        }
    }

    // Whether the value read is in a principal whose class has a type for `format`.
    pub(super) fn is_typed_in_principal(&self, format: &str) -> bool {
        match self.reading.principals {
            PrincipalReading::Schema { typed_formats } => {
                self.in_principal && typed_formats.contains(&format)
            }
            PrincipalReading::Enums | PrincipalReading::EnumsAndDefaults => false,
        }
    }

    // The enums of the principal's members, which its generated principal class types them with.
    fn read_principal_members(&mut self, schema_id: &SchemaId) {
        let ir = self.ir;
        let Some(Schema::Object(schema)) = ir.schemas.get(schema_id.as_str()) else {
            return;
        };

        for (index, property) in schema.properties.iter().enumerate() {
            let at = IrLocation::root()
                .below(&["schemas", schema_id.as_str(), "properties"])
                .at_index(index);

            if self.reading.principals == PrincipalReading::EnumsAndDefaults {
                self.refuse_default(property, &at);
            }

            if let TypeUse::Enum(enum_use) = &property.r#type {
                self.read_enum(enum_use, &at.below(&["type"]));
            }
        }
    }

    // A signed identity's scheme: verified by its template, with a key id the contract writes.
    fn read_signature_scheme(&mut self, scheme_id: &SchemeId, at: &IrLocation) {
        let ir = self.ir;
        let Some(Scheme::Signature(scheme)) = ir.schemes.get(scheme_id.as_str()) else {
            self.refusals.inconsistent(
                SCHEME_UNRESOLVED,
                &format!("The signature scheme '{scheme_id}' is not declared"),
                at,
            );

            return;
        };
        let scheme_at = IrLocation::root().below(&["schemes", scheme_id.as_str()]);

        match &scheme.signature {
            SignatureVerify::Template(template) => {
                if !matches!(template.key, SchemeKey::Value(_)) {
                    self.refusals.waiting(
                        "signature.key.source",
                        "A signature key read from the request",
                        &scheme_at.below(&["signature", "key"]),
                        Delivery::AfterOneZero,
                    );
                }
            }
            SignatureVerify::Application(_) | SignatureVerify::Unknown(_) => {
                self.refusals.waiting(
                    "signature.application",
                    "A signature verified by the application",
                    &scheme_at.below(&["signature"]),
                    Delivery::AfterOneZero,
                );
            }
        }
    }

    pub(super) fn read_requirements(&mut self, operation: &Operation, at: &IrLocation) {
        for (index, requirement) in operation.requires.iter().enumerate() {
            let requirement_at = at.below_index("requires", index);

            match requirement {
                Requirement::Unknown(unknown) => self
                    .refusals
                    .unknown_value(&requirement_at.below(&["kind"]), unknown.tag()),
                Requirement::Right(right) => self.pending(
                    PendingForm::RightRequirement,
                    "requires.right",
                    &format!("The right '{}'", right.right),
                    &requirement_at,
                ),
                Requirement::Rule(rule) => self.read_rule_requirement(rule, &requirement_at),
            }
        }
    }

    fn read_rule_requirement(&mut self, requirement: &RuleRequirement, at: &IrLocation) {
        let rule_id = &requirement.rule;

        if let Some(bucket_id) = &requirement.bucket {
            self.pending(
                PendingForm::Throttle,
                "throttle",
                &format!("The rule '{rule_id}', which throttles,"),
                at,
            );
            self.read_bucket(bucket_id, &at.below(&["bucket"]));
        } else {
            self.pending(
                PendingForm::RuleRequirement,
                "requires.rule",
                &format!("The rule '{rule_id}'"),
                at,
            );
        }

        let proof = self
            .ir
            .rules
            .get(rule_id.as_str())
            .and_then(|rule| rule.proof.as_ref());

        if let Some(proof) = proof
            && proof.r#in != ProofPlacement::Body
        {
            self.refusals.waiting(
                "rule.proof.placement",
                &format!("A rule proof in '{}'", proof.r#in),
                &IrLocation::root().below(&["rules", rule_id.as_str(), "proof", "in"]),
                Delivery::AfterOneZero,
            );
        }
    }

    // The rights, rules and scopes an operation asks: a declared params schema is generated,
    // since the decide request carries it typed, and an extension value is refused once, since
    // no hook request carries it yet.
    pub(super) fn read_access_declarations(&mut self, operation: &Operation) {
        for requirement in &operation.requires {
            match requirement {
                Requirement::Right(right) => {
                    self.read_requirement_declaration(RequirementKind::Right, right.right.as_str());
                }
                Requirement::Rule(rule) => {
                    self.read_requirement_declaration(RequirementKind::Rule, rule.rule.as_str());
                }
                Requirement::Unknown(_) => {}
            }
        }

        for field_right in &operation.field_rights {
            self.read_requirement_declaration(RequirementKind::Right, field_right.right.as_str());
        }

        let ir = self.ir;

        for operation_scope in &operation.scopes {
            let scope_id = operation_scope.scope.as_str();
            let declared = ir.scopes.get(scope_id);

            if let Some(declared) = declared
                && self.first_read_of("scopes", scope_id)
            {
                self.read_declaration_extensions("scope", "scopes", scope_id, &declared.extensions);
            }
        }
    }

    fn read_requirement_declaration(&mut self, kind: RequirementKind, name: &str) {
        let ir = self.ir;
        let declared = match kind {
            RequirementKind::Right => ir
                .rights
                .get(name)
                .map(|right| (right.params.as_ref(), &right.extensions)),
            RequirementKind::Rule => ir
                .rules
                .get(name)
                .map(|rule| (rule.params.as_ref(), &rule.extensions)),
        };
        let Some((params, extensions)) = declared else {
            return;
        };

        if !self.first_read_of(kind.member(), name) {
            return;
        }

        if let Some(params_schema) = params {
            let at = IrLocation::root().below(&[kind.member(), name, "params"]);

            self.read_ref(params_schema, None, &at);
        }

        self.read_declaration_extensions(kind.singular(), kind.member(), name, extensions);
    }

    fn read_declaration_extensions(
        &mut self,
        kind: &str,
        member: &str,
        name: &str,
        extensions: &Extensions,
    ) {
        if extensions.is_empty() {
            return;
        }

        self.refusals.waiting(
            &format!("{kind}.extensions"),
            &format!("An extension value of the {kind} '{name}'"),
            &IrLocation::root().below(&[member, name, "extensions"]),
            Delivery::AfterOneZero,
        );
    }

    fn first_read_of(&mut self, member: &str, name: &str) -> bool {
        self.access_declarations.insert(format!("{member}/{name}"))
    }

    // A throttle rule's bucket: its key reads the request's path, a resolved scope or the
    // principal.
    fn read_bucket(&mut self, bucket_id: &BucketId, at: &IrLocation) {
        let ir = self.ir;
        let Some(bucket) = ir.buckets.get(bucket_id.as_str()) else {
            self.refusals.inconsistent(
                BUCKET_UNDECLARED,
                &format!("The bucket '{bucket_id}' is not declared"),
                at,
            );

            return;
        };

        for (index, source) in bucket.key.iter().enumerate() {
            if !BUCKET_KEY_SOURCES.contains(&source.r#in) || source.name.is_none() {
                self.refusals.waiting(
                    "bucket.key",
                    &format!("A bucket key read from '{}'", source.r#in),
                    &IrLocation::root()
                        .below(&["buckets", bucket_id.as_str(), "key"])
                        .at_index(index),
                    Delivery::AfterOneZero,
                );
            }
        }
    }
}
