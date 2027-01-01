//! The file of the hooks the app answers: one method per identity, right, rule and scope the operations use, and the
//! struct each is asked with.

use indexmap::IndexMap;
use seampact_code_model::{
    AccessPresence, RequirementMember, RequirementName, api_unauthenticated_codes,
    asked_caller_presence, identity_of, is_nullable, principal_facts, refuse_other_scopes,
    refuse_scope_sources, refuse_several_principals, requirement_declarations, right_asks,
    scope_ids, scope_presences, subject_presence, unauthenticated_codes,
};
use seampact_ir::{
    ContractIr, Docs, Identity, Operation, ProofPlacement, Requirement, Right, RightSubject, Rule,
    RuleProof, Scope, SignedIdentity, TypeUse,
};
use seampact_plan::server_forms::{Delivery, Refusals, read_signature_scheme};
use seampact_target::IrLocation;

use crate::doc_comment::declaration_comment;
use crate::go_file::{GoImports, go_file};
use crate::go_framework::GoFramework;
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE};
use crate::go_writer::GoWriter;
use crate::hook_names::{
    BUCKET_FIELD, HookMethodNames, ID_FIELD, OPERATION_FIELD, PARAMS_FIELD, PRINCIPAL_FIELD,
    PROOF_FIELD, PURPOSE_FIELD, SUBJECT_ID_FIELD,
};
use crate::operation_names::OPERATION_ID_TYPE;
use crate::operations_module::ServerPackage;
use crate::redaction::{MemberDisplay, SensitiveSchemas};
use crate::schemas_module::SCHEMAS_PACKAGE;
use crate::struct_member::{StructMember, write_struct};

/// The interface the app implements.
pub(crate) const HOOKS_INTERFACE: &str = "Hooks";

pub(crate) const CREDENTIALS_FIELD: &str = "Credentials";
pub(crate) const RAW_BODY_FIELD: &str = "RawBody";
const DECISION: &str = "seampact.Decision";
const RESOLVED_SCOPE: &str = "seampact.ResolvedScope";

/// The file `hooks.go` of `package`: the interface `Hooks`, then what each of its methods is asked.
///
/// A form this library does not write is refused through `refusals`.
#[must_use]
pub fn hooks_module(
    ir: &ContractIr,
    names: &GoNames,
    package: ServerPackage<'_>,
    framework: GoFramework<'_>,
    refusals: &mut Refusals,
) -> String {
    let mut module = HooksModule {
        ir,
        names,
        types: GoTypes::beside_schemas(ir, names, package.schemas_path),
        schemas_path: package.schemas_path,
        sensitive: SensitiveSchemas::of(ir),
        refusals,
        imports: GoImports::default(),
    };
    let hooks = module.hooks();
    let mut imports = module.imports;
    let mut writer = GoWriter::new();

    if !hooks.is_empty() {
        framework.context_package.add_to(&mut imports);
    }

    writer.blank_line();
    writer.line(&format!(
        "// {HOOKS_INTERFACE} are the app's answers on who calls the api {} and what a caller may do.",
        ir.api.id.as_str()
    ));
    writer.block(&format!("type {HOOKS_INTERFACE} interface"), |body| {
        for hook in &hooks {
            hook.write_method(body, framework.context_type);
        }
    });

    for hook in hooks {
        let comment = format!(
            "// {} is what {} is asked with.",
            hook.names.request, hook.names.method
        );

        write_struct(
            &mut writer,
            &mut imports,
            &hook.names.request,
            &[comment],
            hook.members.into_iter().map(|asked| asked.member).collect(),
        );
    }

    go_file(package.name, &[], &imports, writer)
}

/// The fields of what each hook is asked with, by the name of its request, for the code that asks it.
///
/// [`hooks_module`] reports the forms refused here.
pub(crate) fn asked_fields(
    ir: &ContractIr,
    names: &GoNames,
    schemas_path: &str,
    refusals: &mut Refusals,
) -> IndexMap<String, Vec<AskedField>> {
    let mut module = HooksModule {
        ir,
        names,
        types: GoTypes::beside_schemas(ir, names, schemas_path),
        schemas_path,
        sensitive: SensitiveSchemas::of(ir),
        refusals,
        imports: GoImports::default(),
    };

    module
        .hooks()
        .into_iter()
        .map(|hook| {
            let fields = hook.members.into_iter().map(|asked| AskedField {
                name: asked.member.printed.field,
                type_text: asked.member.field.type_text,
                presence: asked.presence,
            });

            (hook.names.request.clone(), fields.collect())
        })
        .collect()
}

/// A field of what a hook is asked with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskedField {
    pub(crate) name: String,
    pub(crate) type_text: String,
    /// Whether each operation that asks the hook gives it.
    pub(crate) presence: AccessPresence,
}

/// A member of a request, with whether each operation that asks the hook gives it.
struct AskedMember {
    member: StructMember,
    presence: AccessPresence,
}

/// A method of the interface.
struct Hook<'run> {
    names: &'run HookMethodNames,
    /// What it does, after its name.
    summary: String,
    docs: &'run Docs,
    /// The types of the errors it denies with.
    denials: Vec<&'run str>,
    /// Whether some of the operations that ask it do not declare every one of those errors.
    has_codes_of_some_operations: bool,
    answer: String,
    members: Vec<AskedMember>,
}

impl Hook<'_> {
    fn write_method(&self, body: &mut GoWriter, context_type: &str) {
        let HookMethodNames { method, request } = self.names;
        let denials = if self.denials.is_empty() {
            String::new()
        } else {
            format!(" It denies with {}.", self.denials.join(" or "))
        };
        let restriction = if self.has_codes_of_some_operations {
            " An operation that refuses the caller answers only a code it declares; another is an unexpected error."
        } else {
            ""
        };
        let sentence = format!("{method} {}.{denials}{restriction}", self.summary);

        body.blank_line();
        body.lines(&declaration_comment(&sentence, self.docs, None));
        body.line(&format!(
            "{method}(c {context_type}, req {request}) ({}, error)",
            self.answer
        ));
    }
}

struct HooksModule<'module, 'run> {
    ir: &'run ContractIr,
    names: &'run GoNames,
    types: GoTypes<'run>,
    schemas_path: &'run str,
    sensitive: SensitiveSchemas<'run>,
    refusals: &'module mut Refusals,
    imports: GoImports,
}

/// The type of the caller of some operations.
struct Caller {
    type_name: String,
    presence: AccessPresence,
}

/// The member that gives a hook its caller.
fn principal_member(caller: &Caller) -> AskedMember {
    let (pointer, comment) = match caller.presence {
        AccessPresence::Always => ("", "is the caller."),
        AccessPresence::Sometimes => ("*", "is the caller, nil for a guest."),
    };
    let principal = member(
        PRINCIPAL_FIELD,
        "principal",
        format!("{pointer}{SCHEMAS_PACKAGE}.{}", caller.type_name),
        MemberDisplay::Redacted,
        comment,
    );

    principal.given(caller.presence)
}

// A hook `GoNames` lacks was refused there.
impl<'run> HooksModule<'_, 'run> {
    fn hooks(&mut self) -> Vec<Hook<'run>> {
        let mut hooks = self.identities();

        hooks.extend(self.requirements());
        hooks.extend(self.scopes());

        hooks
    }

    fn identities(&mut self) -> Vec<Hook<'run>> {
        let ir = self.ir;
        let mut hooks = Vec::new();

        for (id, identity) in &ir.identities {
            let id = id.as_str();
            let Some(names) = self.names.hooks.identities.get(id) else {
                continue;
            };
            let operations: Vec<&Operation> = ir
                .operations
                .iter()
                .filter(|operation| {
                    identity_of(operation).is_some_and(|identity| identity.as_str() == id)
                })
                .collect();
            let at = IrLocation::root().below(&["identities", id]);
            let (docs, evidence) = match identity {
                Identity::Credential(credential) => (&credential.docs, self.credentials()),
                Identity::Signed(signed) => (&signed.docs, self.raw_body(signed, &at)),
                Identity::Unknown(unknown) => {
                    self.refusals
                        .unknown_value(&at.below(&["kind"]), unknown.tag());

                    continue;
                }
            };
            let Some(caller) = self.caller("identity", id, &operations, &at) else {
                continue;
            };

            let codes = identity_denial_codes(ir, id);

            hooks.push(Hook {
                names,
                summary: format!("tells who calls under the identity {id}"),
                docs,
                denials: self.error_types(&codes),
                // One code is that of every operation that answers a denial.
                has_codes_of_some_operations: codes.len() > 1,
                answer: format!("*{SCHEMAS_PACKAGE}.{}", caller.type_name),
                members: vec![operation_member(), evidence],
            });
        }

        hooks
    }

    fn requirements(&mut self) -> Vec<Hook<'run>> {
        let ir = self.ir;
        let mut rights = Vec::new();
        let mut rules = Vec::new();

        for asked in requirement_declarations(ir) {
            let id = asked.name.as_str();

            match asked.member {
                RequirementMember::Rights => {
                    let names = self.names.hooks.rights.get(id);

                    if let (Some(names), Some(right)) = (names, ir.rights.get(id)) {
                        rights.push(Hook {
                            names,
                            summary: format!("decides whether the caller has the right {id}"),
                            docs: &right.docs,
                            denials: self.error_types(&asked.codes),
                            has_codes_of_some_operations: false,
                            answer: self.decision(),
                            members: self.right_members(&asked, right),
                        });
                    }
                }
                RequirementMember::Rules => {
                    let names = self.names.hooks.rules.get(id);

                    if let (Some(names), Some(rule)) = (names, ir.rules.get(id)) {
                        rules.push(Hook {
                            names,
                            summary: format!("decides whether the request meets the rule {id}"),
                            docs: &rule.docs,
                            denials: self.error_types(&asked.codes),
                            has_codes_of_some_operations: false,
                            answer: self.decision(),
                            members: self.rule_members(&asked, rule),
                        });
                    }
                }
            }
        }

        rights.extend(rules);

        rights
    }

    fn scopes(&mut self) -> Vec<Hook<'run>> {
        let ir = self.ir;
        let mut hooks = Vec::new();

        for (id, scope) in &ir.scopes {
            let id = id.as_str();
            let Some(names) = self.names.hooks.scopes.get(id) else {
                continue;
            };
            let codes: Vec<String> = scope.errors.iter().map(ToString::to_string).collect();

            self.imports.module(RUNTIME_PACKAGE);
            hooks.push(Hook {
                names,
                summary: format!("finds the scope {id} of the path"),
                docs: &scope.docs,
                denials: self.error_types(&codes),
                has_codes_of_some_operations: false,
                answer: format!("*{RESOLVED_SCOPE}"),
                members: self.scope_members(id, scope),
            });
        }

        hooks
    }

    fn credentials(&mut self) -> AskedMember {
        self.imports.module(RUNTIME_PACKAGE);

        member(
            CREDENTIALS_FIELD,
            "credentials",
            "seampact.Credentials".to_owned(),
            MemberDisplay::Redacted,
            "are those the request carries, by security scheme.",
        )
    }

    fn raw_body(&mut self, signed: &SignedIdentity, at: &IrLocation) -> AskedMember {
        read_signature_scheme(
            self.ir,
            &signed.signed,
            &at.below(&["signed"]),
            self.refusals,
        );

        member(
            RAW_BODY_FIELD,
            "rawBody",
            "[]byte".to_owned(),
            MemberDisplay::Redacted,
            "is the decompressed bytes the signature covers.",
        )
    }

    fn scope_members(&mut self, id: &str, scope: &Scope) -> Vec<AskedMember> {
        let at = IrLocation::root().below(&["scopes", id]);
        let operations: Vec<&Operation> = self
            .ir
            .operations
            .iter()
            .filter(|operation| scope_ids(operation).contains(&id))
            .collect();

        refuse_scope_sources(self.ir, id, self.refusals);

        let resolved_id = self.held(
            ID_FIELD,
            "id",
            &scope.id_schema,
            AccessPresence::Always,
            &at.below(&["idSchema"]),
            "is the scope's id in the path, already checked.",
        );
        let mut members = vec![operation_member(), resolved_id];

        members.extend(self.principal("scope", id, &operations, &at));

        let earlier: Vec<Vec<&str>> = operations
            .iter()
            .map(|operation| {
                let ids = scope_ids(operation);

                ids.into_iter().take_while(|each| *each != id).collect()
            })
            .collect();

        members.extend(self.resolved_scopes(&earlier));

        members
    }

    fn right_members(&mut self, asked: &RequirementName<'run>, right: &Right) -> Vec<AskedMember> {
        let id = asked.name.as_str();
        let at = IrLocation::root().below(&["rights", id]);
        let asks = right_asks(self.ir, id);
        let has_params = AccessPresence::always_if(asks.iter().all(|ask| ask.has_params));
        let mut members = vec![operation_member()];

        let caller = self.caller("right", id, &asked.operations, &at);

        members.extend(caller.map(|caller| {
            principal_member(&Caller {
                presence: asked_caller_presence(self.ir, &asks),
                ..caller
            })
        }));
        members.extend(self.params(asked, has_params));

        match &right.subject {
            RightSubject::NoSubject(_) => {}
            RightSubject::Scope(subject) => {
                refuse_other_scopes(&subject.scope, &asks, self.refusals);
            }
            RightSubject::Resource(subject) => {
                let presence = subject_presence(self.ir, &asks, self.refusals);

                members.push(self.held(
                    SUBJECT_ID_FIELD,
                    "subjectId",
                    &subject.id_schema,
                    presence,
                    &at.below(&["subject", "idSchema"]),
                    match presence {
                        AccessPresence::Always => "is the id of the resource the right is asked on.",
                        AccessPresence::Sometimes => {
                            "is the id of the resource the right is asked on, nil when the request gives none."
                        }
                    },
                ));
            }
            RightSubject::Unknown(unknown) => self
                .refusals
                .unknown_value(&at.below(&["subject", "kind"]), unknown.tag()),
        }

        members.extend(self.operation_scopes(&asked.operations));
        self.imports.module(RUNTIME_PACKAGE);
        members.push(member(
            PURPOSE_FIELD,
            "purpose",
            "seampact.Purpose".to_owned(),
            MemberDisplay::Value,
            "tells whether the operation asks, its zero value, or one of its fields.",
        ));

        members
    }

    fn rule_members(&mut self, asked: &RequirementName<'run>, rule: &Rule) -> Vec<AskedMember> {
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
        let mut members = vec![operation_member()];

        members.extend(self.principal("rule", id, &asked.operations, &at));
        members.extend(self.params(asked, has_params));

        if let Some(proof) = &rule.proof {
            members.extend(self.proof(proof, &at.below(&["proof"])));
        }

        if rule.takes_bucket {
            self.imports.module(RUNTIME_PACKAGE);
            members.push(member(
                BUCKET_FIELD,
                "bucket",
                "seampact.ThrottleBucket".to_owned(),
                MemberDisplay::Value,
                "is what to count the request in.",
            ));
        }

        members.extend(self.operation_scopes(&asked.operations));

        members
    }

    /// The proof a rule reads from the body; no server reads one from another place.
    fn proof(&mut self, proof: &RuleProof, at: &IrLocation) -> Option<AskedMember> {
        match &proof.r#in {
            ProofPlacement::Body => {
                let comment = if is_nullable(&proof.schema) {
                    "is what the caller sent to meet the rule, already checked against its schema, nil for null."
                } else {
                    "is what the caller sent to meet the rule, already checked against its schema."
                };
                let mut member = self.held(
                    PROOF_FIELD,
                    "proof",
                    &proof.schema,
                    AccessPresence::Always,
                    &at.below(&["schema"]),
                    comment,
                );

                // A proof is a secret, such as a password, whether or not its schema says so.
                member.member.printed.display = MemberDisplay::Redacted;
                member.member.leads_to_a_secret = true;

                return Some(member);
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

        None
    }

    fn params(
        &mut self,
        asked: &RequirementName<'_>,
        presence: AccessPresence,
    ) -> Option<AskedMember> {
        let params = asked.params.as_ref()?;
        let type_name = self
            .types
            .schema_type(&params.schema, &params.location, self.refusals);
        let is_secret = self.sensitive.contains(&params.schema);
        let (pointer, display, comment) = match presence {
            AccessPresence::Always => (
                "",
                MemberDisplay::Value,
                "are the parameters the contract gives where it asks.",
            ),
            AccessPresence::Sometimes => (
                "*",
                if is_secret {
                    MemberDisplay::Text
                } else {
                    MemberDisplay::Value
                },
                "are the parameters the contract gives where it asks, nil where it gives none.",
            ),
        };

        self.imports.module(self.schemas_path);

        let mut params = member(
            PARAMS_FIELD,
            "params",
            format!("{pointer}{SCHEMAS_PACKAGE}.{type_name}"),
            display,
            comment,
        );

        params.member.leads_to_a_secret = is_secret;

        Some(params.given(presence))
    }

    fn principal(
        &mut self,
        kind: &str,
        id: &str,
        operations: &[&Operation],
        at: &IrLocation,
    ) -> Option<AskedMember> {
        self.caller(kind, id, operations, at)
            .map(|caller| principal_member(&caller))
    }

    /// The caller of `operations`, which ask the declaration `id` of the `kind` given; none when they are all public.
    fn caller(
        &mut self,
        kind: &str,
        id: &str,
        operations: &[&Operation],
        at: &IrLocation,
    ) -> Option<Caller> {
        let types = self.types;
        let mut type_names = Vec::new();
        let facts = principal_facts(
            self.ir,
            operations,
            self.refusals,
            |schema, schema_at, refusals| {
                type_names.push(types.schema_type(schema.as_str(), schema_at, refusals));
            },
        )?;

        refuse_several_principals(&facts.schemas, kind, id, at, self.refusals);

        // Without a type, the principal was refused.
        let type_name = type_names.into_iter().next()?;

        self.imports.module(self.schemas_path);

        Some(Caller {
            type_name,
            presence: facts.presence,
        })
    }

    fn operation_scopes(&mut self, operations: &[&Operation]) -> Vec<AskedMember> {
        let resolved: Vec<Vec<&str>> = operations.iter().copied().map(scope_ids).collect();

        self.resolved_scopes(&resolved)
    }

    /// A member per scope of `resolved`, a list per operation.
    fn resolved_scopes(&mut self, resolved: &[Vec<&str>]) -> Vec<AskedMember> {
        let mut members = Vec::new();

        for (scope_id, presence) in scope_presences(resolved) {
            // A field `GoNames` lacks was refused there.
            let Some(field) = self.names.hooks.scope_fields.get(scope_id) else {
                continue;
            };
            let (pointer, comment) = match presence {
                AccessPresence::Always => ("", format!("is the resolved scope {scope_id}.")),
                AccessPresence::Sometimes => (
                    "*",
                    format!("is the resolved scope {scope_id}, nil on an operation without it."),
                ),
            };

            self.imports.module(RUNTIME_PACKAGE);
            let scope = member(
                field,
                scope_id,
                format!("{pointer}{RESOLVED_SCOPE}"),
                MemberDisplay::Redacted,
                &comment,
            );

            members.push(scope.given(presence));
        }

        members
    }

    /// A member that holds a value of `type_use`, nil when `presence` lets it be missing.
    fn held(
        &mut self,
        field: &str,
        log_key: &str,
        type_use: &TypeUse,
        presence: AccessPresence,
        at: &IrLocation,
        comment: &str,
    ) -> AskedMember {
        let type_text = match presence {
            AccessPresence::Always => {
                self.types
                    .type_text(type_use, at, &mut self.imports, self.refusals)
            }
            AccessPresence::Sometimes => {
                self.types
                    .optional_type(type_use, at, &mut self.imports, self.refusals)
            }
        };
        let held = StructMember::holding(field, type_text, type_use, &self.sensitive);

        with_text(held, log_key, comment).given(presence)
    }

    fn decision(&mut self) -> String {
        self.imports.module(RUNTIME_PACKAGE);

        DECISION.to_owned()
    }

    /// The types of the errors of `codes`.
    fn error_types(&self, codes: &[String]) -> Vec<&'run str> {
        codes
            .iter()
            .filter_map(|code| self.names.error_types.get(code))
            .map(String::as_str)
            .collect()
    }
}

/// The codes the hook of the identity `id` denies with: those its operations declare, or else the api's own when each of
/// them makes a guest of a refused caller.
pub(crate) fn identity_denial_codes(ir: &ContractIr, id: &str) -> Vec<String> {
    let codes = unauthenticated_codes(ir, id);

    if codes.is_empty() {
        return api_unauthenticated_codes(ir);
    }

    codes
}

fn operation_member() -> AskedMember {
    member(
        OPERATION_FIELD,
        "operation",
        OPERATION_ID_TYPE.to_owned(),
        MemberDisplay::Value,
        "is the operation called.",
    )
}

/// A member whose comment is its name, then `comment`.
fn member(
    field: &str,
    log_key: &str,
    type_text: String,
    display: MemberDisplay,
    comment: &str,
) -> AskedMember {
    with_text(
        StructMember::new(field, type_text, display),
        log_key,
        comment,
    )
}

fn with_text(mut member: StructMember, log_key: &str, comment: &str) -> AskedMember {
    member.field.comment = vec![format!("// {} {comment}", member.printed.field)];
    log_key.clone_into(&mut member.printed.log_key);

    AskedMember {
        member,
        presence: AccessPresence::Always,
    }
}

impl AskedMember {
    fn given(self, presence: AccessPresence) -> Self {
        Self { presence, ..self }
    }
}
