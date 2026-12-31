//! The steps of the method `access`: the caller, the scopes, the outermost first, then the rights and rules in their
//! declared order. Each stops the request at its first refusal.

use indexmap::IndexMap;
use seampact_code_model::{
    AccessPresence, RequirementMember, access_identity, is_nullable, principal_schema,
    requirement_declarations, unauthenticated_codes,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{
    Access, ContractIr, ErrorCode, Identity, Operation, OperationScope, RefusedCredential,
    Requirement, RightRequirement, RuleRequirement, Schema, SchemaId, ValueSource, ValueSourceIn,
};
use seampact_json::JsonValue;
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use crate::checks_module::{EarlyMember, ReadFunctions};
use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_types::GoTypes;
use crate::go_value::{keyed_value, one_line_value};
use crate::go_writer::GoWriter;
use crate::hook_names::{
    BUCKET_FIELD, HookMethodNames, ID_FIELD, OPERATION_FIELD, PARAMS_FIELD, PRINCIPAL_FIELD,
    PROOF_FIELD, PURPOSE_FIELD, SUBJECT_ID_FIELD,
};
use crate::hooks_module::{AskedField, CREDENTIALS_FIELD, RAW_BODY_FIELD};
use crate::operation_names::OperationNames;
use crate::steps_module::nameless;
use crate::value_walk::VALUE;

const PRINCIPAL_VARIABLE: &str = "principal";

/// What the steps of one operation are written from, and to.
pub(super) struct AccessSteps<'run, 'out> {
    pub(super) ir: &'run ContractIr,
    pub(super) names: &'run GoNames,
    pub(super) schemas_path: &'run str,
    /// The fields of what each hook is asked with, by the name of its request.
    pub(super) asked: &'out IndexMap<String, Vec<AskedField>>,
    /// The place of the operation in the contract.
    pub(super) index: usize,
    pub(super) operation: &'run Operation,
    pub(super) operation_names: &'run OperationNames,
    pub(super) at: IrLocation,
    pub(super) reads: &'out mut ReadFunctions<'run>,
    pub(super) refusals: &'out mut Refusals,
    pub(super) imports: &'out mut GoImports,
    pub(super) body: GoWriter,
    /// The variables of the method so far, each with its type when a hook is asked with it.
    pub(super) declared: Vec<Variable>,
}

/// A variable of the method.
#[derive(Debug, Clone)]
pub(super) struct Variable {
    name: String,
    type_text: String,
}

/// A value a hook is asked with.
struct Given {
    text: String,
    /// Its type, unless it can only be the one the field has.
    type_text: Option<String>,
    /// Whether it is a pointer that may be nil.
    presence: AccessPresence,
}

impl Given {
    fn held(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            type_text: None,
            presence: AccessPresence::Always,
        }
    }

    fn typed(variable: Variable) -> Self {
        Self {
            type_text: Some(variable.type_text),
            ..Self::held(variable.name)
        }
    }
}

type GivenFields = IndexMap<&'static str, Given>;

impl<'run> AccessSteps<'run, '_> {
    pub(super) fn write(&mut self) -> Result<(), InternalError> {
        let operation = self.operation;

        self.caller()?;

        for (index, scope) in operation.scopes.iter().enumerate() {
            let earlier = operation.scopes.get(..index).unwrap_or_default();

            self.scope(scope, earlier)?;
        }

        for (index, requirement) in operation.requires.iter().enumerate() {
            let at = self.at.below_index("requires", index);

            match requirement {
                Requirement::Right(right) => self.right(right, &at)?,
                Requirement::Rule(rule) => self.rule(rule, index, &at)?,
                Requirement::Unknown(unknown) => self
                    .refusals
                    .unknown_value(&at.below(&["kind"]), unknown.tag()),
            }
        }

        Ok(())
    }

    /// Writes who calls: nobody for a public operation, a guest or a principal for an optional access.
    fn caller(&mut self) -> Result<(), InternalError> {
        let Some(access) = access_identity(self.operation) else {
            if let Access::Unknown(unknown) = &self.operation.access {
                self.refusals
                    .unknown_value(&self.at.below(&["access", "kind"]), unknown.tag());
            }

            return Ok(());
        };
        let id = access.identity.as_str();
        let is_signed = matches!(self.ir.identities.get(id), Some(Identity::Signed(_)));
        let contract = format!("identity{}", self.operation_names.stem());
        let schema = principal_schema(self.ir, access.identity)
            .ok_or_else(|| nameless("principal of the identity", id))?;
        let check = self.reads.principal(schema)?;

        let Access::Optional(optional) = &self.operation.access else {
            let evidence = if is_signed {
                (RAW_BODY_FIELD, Given::held("x.RawBody()"))
            } else {
                self.assign("credentials", &format!("x.RequiredCredentials({contract})"));
                self.stop_on_error();

                (CREDENTIALS_FIELD, Given::held("credentials"))
            };
            let mut body = std::mem::take(&mut self.body);

            self.authentication(&mut body, id, evidence)?;
            write_return_on_error(&mut body);
            write_principal_check(&mut body, &contract, &check);
            body.line(&format!("{VALUE}.Principal = *{PRINCIPAL_VARIABLE}"));
            self.body = body;
            self.declare(PRINCIPAL_VARIABLE);
            self.declare("err");

            return Ok(());
        };

        if is_signed {
            self.refusals.waiting(
                "access.optional.signed",
                "A guest beside callers who sign their requests",
                &self.at.below(&["access"]),
                Delivery::Consumer,
            );

            return Ok(());
        }

        let mut known = GoWriter::new();

        self.authentication(
            &mut known,
            id,
            (CREDENTIALS_FIELD, Given::held("credentials")),
        )?;

        match &optional.on_refused {
            RefusedCredential::Reject => {
                write_return_on_error(&mut known);
                write_principal_check(&mut known, &contract, &check);
                known.line(&format!("{VALUE}.Principal = {PRINCIPAL_VARIABLE}"));
            }
            RefusedCredential::Anonymous => {
                // A denial makes a guest of the caller; a hook that failed told nothing about them.
                known.block("if err != nil && !seampact.IsDenial(err)", |failed| {
                    failed.line("return err");
                });
                known.blank_line();
                known.block("if err == nil", |accepted| {
                    write_principal_check(accepted, &contract, &check);
                    accepted.line(&format!("{VALUE}.Principal = {PRINCIPAL_VARIABLE}"));
                });
            }
            RefusedCredential::Unknown(unknown) => self
                .refusals
                .unknown_value(&self.at.below(&["access", "onRefused"]), unknown.as_str()),
        }

        self.assign(
            "credentials, isKnown",
            &format!("x.Credentials({contract})"),
        );
        self.stop_on_error();
        self.body.block("if isKnown", |inside| {
            inside.line(known.finish().trim_matches('\n'));
        });

        Ok(())
    }

    /// Writes to `body` the question to the hook of the identity `id`, whose answer is `principal` or `err`.
    fn authentication(
        &mut self,
        body: &mut GoWriter,
        id: &str,
        evidence: (&'static str, Given),
    ) -> Result<(), InternalError> {
        let hook = named(&self.names.hooks.identities, "identity", id)?;
        let Some(question) = self.question(hook, GivenFields::from([evidence]), &[])? else {
            return Ok(());
        };
        let codes = unauthenticated_codes(self.ir, id);

        body.blank_line();
        body.line(&format!(
            "{PRINCIPAL_VARIABLE}, err := hooks.{}(c, {question})",
            hook.method
        ));
        body.line(&format!(
            "{PRINCIPAL_VARIABLE}, err = seampact.Answered({PRINCIPAL_VARIABLE}, err{})",
            code_arguments(codes.iter().map(String::as_str))
        ));

        Ok(())
    }

    fn scope(
        &mut self,
        scope: &'run OperationScope,
        earlier: &'run [OperationScope],
    ) -> Result<(), InternalError> {
        let id = scope.scope.as_str();
        let hook = named(&self.names.hooks.scopes, "scope", id)?;
        let field = self.scope_field(id)?;
        let resolved = format!("resolved{field}");
        let name = scope.source.name.as_deref().unwrap_or_default();
        // The hooks refuse an id read from another place.
        let checked = self.path_value(name)?;
        let given = GivenFields::from([(ID_FIELD, Given::typed(checked))]);
        let Some(question) = self.question(hook, given, earlier)? else {
            return Ok(());
        };
        let codes = self
            .ir
            .scopes
            .get(id)
            .into_iter()
            .flat_map(|scope| &scope.errors)
            .map(ErrorCode::as_str);
        let codes = code_arguments(codes);

        self.assign(&resolved, &format!("hooks.{}(c, {question})", hook.method));
        self.body.line(&format!(
            "{resolved}, err = seampact.Answered({resolved}, err{codes})"
        ));
        self.stop_on_error();
        self.body
            .line(&format!("{VALUE}.Scopes.{field} = *{resolved}"));
        self.body.blank_line();

        Ok(())
    }

    fn right(
        &mut self,
        requirement: &'run RightRequirement,
        at: &IrLocation,
    ) -> Result<(), InternalError> {
        let id = requirement.right.as_str();
        let hook = named(&self.names.hooks.rights, "right", id)?;
        let is_asked_on_an_id = self
            .fields_of(hook)?
            .iter()
            .any(|field| field.name == SUBJECT_ID_FIELD);
        let mut given = GivenFields::new();

        if let Some(subject) = requirement.subject.as_ref().filter(|_| is_asked_on_an_id) {
            let source_at = at.below(&["subject", "source"]);
            let Some(subject_id) =
                self.source_value("right.subject.source", &subject.source, &source_at)?
            else {
                return Ok(());
            };

            given.insert(SUBJECT_ID_FIELD, subject_id);
        }

        self.requirement(
            RequirementMember::Rights,
            id,
            hook,
            requirement.params.as_ref(),
            given,
            at,
        )
    }

    fn rule(
        &mut self,
        requirement: &'run RuleRequirement,
        index: usize,
        at: &IrLocation,
    ) -> Result<(), InternalError> {
        let id = requirement.rule.as_str();
        let hook = named(&self.names.hooks.rules, "rule", id)?;
        let mut given = GivenFields::new();

        if let Some(bucket_id) = &requirement.bucket {
            let Some(bucket) = self.bucket(bucket_id.as_str(), at)? else {
                return Ok(());
            };

            given.insert(BUCKET_FIELD, bucket);
        }

        if let Some(proof) = self.ir.rules.get(id).and_then(|rule| rule.proof.as_ref()) {
            let variable = format!("proof{index}");
            let checked = self.early_value(EarlyMember::Proof(&proof.name), variable)?;

            given.insert(PROOF_FIELD, Given::typed(checked));
        }

        self.requirement(
            RequirementMember::Rules,
            id,
            hook,
            requirement.params.as_ref(),
            given,
            at,
        )
    }

    /// Writes the question to the hook of a right or a rule, which lets the caller through or stops the request.
    fn requirement(
        &mut self,
        member: RequirementMember,
        id: &str,
        hook: &'run HookMethodNames,
        params: Option<&JsonValue>,
        mut given: GivenFields,
        at: &IrLocation,
    ) -> Result<(), InternalError> {
        let declaration = requirement_declarations(self.ir)
            .into_iter()
            .find(|asked| asked.member == member && asked.name == id)
            .ok_or_else(|| nameless("requirement", id))?;

        if let (Some(params), Some(declared)) = (params, &declaration.params) {
            let schema = SchemaId::new(declared.schema.clone());
            let Some(literal) = self.params_literal(&schema, params, &at.below(&["params"]))?
            else {
                return Ok(());
            };

            given.insert(PARAMS_FIELD, Given::held(literal));
        }

        let scopes = &self.operation.scopes;
        let Some(question) = self.question(hook, given, scopes)? else {
            return Ok(());
        };
        let codes = code_arguments(declaration.codes.iter().map(String::as_str));

        self.assign("decision", &format!("hooks.{}(c, {question})", hook.method));
        self.body.block(
            &format!("if err = seampact.Decide(decision, err{codes}); err != nil"),
            |denied| denied.line("return err"),
        );
        self.body.blank_line();

        Ok(())
    }

    /// The bucket `id`, with the key of this request, written before it; none when a source of its key is refused.
    fn bucket(&mut self, id: &str, at: &IrLocation) -> Result<Option<Given>, InternalError> {
        let bucket = self
            .ir
            .buckets
            .get(id)
            .ok_or_else(|| InternalError::new(format!("the bucket '{id}' is not declared")))?;
        let mut arguments = vec![string_literal(id)];

        for source in &bucket.key {
            let Some(value) = self.source_value("bucket.key", source, &at.below(&["bucket"]))?
            else {
                return Ok(None);
            };

            arguments.push(value.text);
        }

        self.assign(
            "bucketKey",
            &format!("x.ThrottleKey({})", arguments.join(", ")),
        );
        self.stop_on_error();

        let mut fields = vec![
            ("ID".to_owned(), string_literal(id)),
            ("Key".to_owned(), "bucketKey".to_owned()),
        ];

        if let Some(limit) = bucket.limit {
            fields.push(("Limit".to_owned(), limit.to_string()));
        }

        if let Some(window) = bucket.window_ms {
            self.imports.standard("time");
            fields.push(("Window".to_owned(), format!("{window} * time.Millisecond")));
        }

        Ok(Some(Given::held(one_line_value(
            "seampact.ThrottleBucket",
            &fields,
        ))))
    }

    /// The value `source` names, checked before it is read; none when this library reads none there, refused as `form`.
    fn source_value(
        &mut self,
        form: &str,
        source: &ValueSource,
        at: &IrLocation,
    ) -> Result<Option<Given>, InternalError> {
        let name = source.name.as_deref().unwrap_or_default();
        let value = match &source.r#in {
            ValueSourceIn::Path => Some(Given::typed(self.path_value(name)?)),
            ValueSourceIn::Scope => self.scope_id(name)?.map(Given::typed),
            ValueSourceIn::Principal => self.principal_member(name)?,
            // The request is not validated yet, so these are not checked.
            ValueSourceIn::Query
            | ValueSourceIn::Header
            | ValueSourceIn::Body
            | ValueSourceIn::HolderField
            | ValueSourceIn::Host
            | ValueSourceIn::Subdomain
            | ValueSourceIn::Address
            | ValueSourceIn::Resolver => None,
            ValueSourceIn::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["in"]), unknown.as_str());

                return Ok(None);
            }
        };

        if value.is_none() {
            self.refusals.waiting(
                form,
                &format!("A value read from '{name}' of '{}' for a hook", source.r#in),
                &at.below(&["in"]),
                Delivery::Consumer,
            );
        }

        Ok(value)
    }

    /// The checked id of the scope `id`; none when the operation has no such scope in its path.
    fn scope_id(&mut self, id: &str) -> Result<Option<Variable>, InternalError> {
        let source = self
            .operation
            .scopes
            .iter()
            .find(|scope| scope.scope.as_str() == id)
            .map(|scope| &scope.source)
            .filter(|source| source.r#in == ValueSourceIn::Path);
        let Some(name) = source.and_then(|source| source.name.as_deref()) else {
            return Ok(None);
        };

        self.path_value(name).map(Some)
    }

    /// The member `name` of the principal; none when a caller may have no value for it.
    fn principal_member(&mut self, name: &str) -> Result<Option<Given>, InternalError> {
        // The principal of an optional access may be absent.
        let Access::Identity(access) = &self.operation.access else {
            return Ok(None);
        };
        let Some(schema) = principal_schema(self.ir, &access.identity) else {
            return Ok(None);
        };
        let Some(Schema::Object(principal)) = self.ir.schemas.get(schema.as_str()) else {
            return Ok(None);
        };
        let Some(property) = principal.properties.iter().find(|property| {
            property.name == name
                && !property.optional
                && property.default.is_none()
                && !is_nullable(&property.r#type)
        }) else {
            return Ok(None);
        };
        let field = self
            .names
            .fields
            .get(schema.as_str())
            .and_then(|fields| fields.get(name))
            .ok_or_else(|| nameless("member", name))?;
        // The type is only compared: the file does not name it.
        let type_text = GoTypes::beside_schemas(self.ir, self.names, self.schemas_path).type_text(
            &property.r#type,
            &self.at,
            &mut GoImports::default(),
            self.refusals,
        );

        Ok(Some(Given {
            type_text: Some(type_text),
            ..Given::held(format!("{VALUE}.Principal.{field}"))
        }))
    }

    /// The variable of the path parameter `name`, checked where it is first needed.
    fn path_value(&mut self, name: &str) -> Result<Variable, InternalError> {
        let field = self
            .operation_names
            .path
            .as_ref()
            .and_then(|path| path.fields.get(name))
            .ok_or_else(|| nameless("path parameter", name))?;
        let variable = format!("path{field}");

        if let Some(checked) = self.declared.iter().find(|each| each.name == variable) {
            return Ok(checked.clone());
        }

        self.early_value(EarlyMember::Path(name), variable)
    }

    /// Writes the check of `member`, whose issues alone answer the request, and keeps its value in `variable`.
    ///
    /// The handler reads its own value once the whole request is checked.
    fn early_value(
        &mut self,
        member: EarlyMember<'_>,
        variable: String,
    ) -> Result<Variable, InternalError> {
        let check =
            self.reads
                .early_check(self.index, member, &variable, self.imports, self.refusals)?;

        self.body.blank_line();

        if !self.is_declared("issues") {
            self.body.line("issues := new(seampact.Issues)");
            self.declare("issues");
        }

        self.body
            .line(&format!("var {variable} {}", check.type_text));
        self.body.blank_line();
        self.body.line(&check.statements);
        self.body.blank_line();
        self.body.block("if issues.Any()", |refused| {
            refused.line("return x.Invalid(issues)");
        });
        self.body.blank_line();

        let checked = Variable {
            name: variable,
            type_text: check.type_text,
        };

        self.declared.push(checked.clone());

        Ok(checked)
    }

    /// What `hook` is asked with: `given`, the caller and the ids of `resolved`; none when a value has another type.
    fn question(
        &mut self,
        hook: &HookMethodNames,
        mut given: GivenFields,
        resolved: &[OperationScope],
    ) -> Result<Option<String>, InternalError> {
        let mut written = Vec::new();

        given.insert(
            OPERATION_FIELD,
            Given::held(&self.operation_names.id_constant),
        );

        match &self.operation.access {
            Access::Identity(_) => {
                given.insert(PRINCIPAL_FIELD, Given::held(format!("{VALUE}.Principal")));
            }
            Access::Optional(_) => {
                given.insert(
                    PRINCIPAL_FIELD,
                    Given {
                        presence: AccessPresence::Sometimes,
                        ..Given::held(format!("{VALUE}.Principal"))
                    },
                );
            }
            Access::Public(_) | Access::Unknown(_) => {}
        }

        let mut scopes = IndexMap::new();

        for scope in resolved {
            let field = self.scope_field(scope.scope.as_str())?;

            scopes.insert(field, Given::held(format!("{VALUE}.Scopes.{field}")));
        }

        for field in self.fields_of(hook)? {
            let name = field.name.as_str();
            let Some(value) = given.get(name).or_else(|| scopes.get(name)) else {
                // The zero purpose is the operation's own.
                if name == PURPOSE_FIELD || field.presence == AccessPresence::Sometimes {
                    continue;
                }

                return Err(InternalError::new(format!(
                    "nothing gives the field '{name}' of {}",
                    hook.request
                )));
            };
            let is_pointer = field.presence == AccessPresence::Sometimes;
            let expected = if is_pointer {
                field.type_text.trim_start_matches('*')
            } else {
                field.type_text.as_str()
            };

            if value
                .type_text
                .as_deref()
                .is_some_and(|own| own != expected)
            {
                self.refusals.waiting(
                    "hook.value.type",
                    &format!(
                        "The value of '{name}' for {}, whose schema in the operation has another type,",
                        hook.method
                    ),
                    &self.at,
                    Delivery::Consumer,
                );

                return Ok(None);
            }

            let text = match (value.presence, field.presence) {
                (AccessPresence::Always, AccessPresence::Sometimes)
                    if field.type_text.starts_with('*') =>
                {
                    format!("new({})", value.text)
                }
                (AccessPresence::Sometimes, AccessPresence::Always) => {
                    return Err(InternalError::new(format!(
                        "the field '{name}' of {} may have no value",
                        hook.request
                    )));
                }
                _ => value.text.clone(),
            };

            written.push((name.to_owned(), text));
        }

        Ok(Some(keyed_value(&hook.request, &written)))
    }

    fn fields_of(&self, hook: &HookMethodNames) -> Result<&'_ [AskedField], InternalError> {
        self.asked
            .get(&hook.request)
            .map(Vec::as_slice)
            .ok_or_else(|| nameless("hook", &hook.method))
    }

    fn scope_field(&self, id: &str) -> Result<&'run str, InternalError> {
        self.names
            .hooks
            .scope_fields
            .get(id)
            .map(String::as_str)
            .ok_or_else(|| nameless("scope", id))
    }

    /// Writes `variables, err` from `call`, declared with the first call that sets one of them.
    fn assign(&mut self, variables: &str, call: &str) {
        let is_new = variables.split(", ").any(|name| !self.is_declared(name));
        let operator = if is_new { ":=" } else { "=" };

        self.body.blank_line();
        self.body
            .line(&format!("{variables}, err {operator} {call}"));

        for name in variables.split(", ") {
            self.declare(name);
        }

        self.declare("err");
    }

    fn is_declared(&self, name: &str) -> bool {
        self.declared.iter().any(|variable| variable.name == name)
    }

    /// Records a variable no hook is asked with as it stands.
    fn declare(&mut self, name: &str) {
        if !self.is_declared(name) {
            self.declared.push(Variable {
                name: name.to_owned(),
                type_text: String::new(),
            });
        }
    }

    fn stop_on_error(&mut self) {
        write_return_on_error(&mut self.body);
    }
}

fn write_return_on_error(body: &mut GoWriter) {
    body.block("if err != nil", |failed| failed.line("return err"));
    body.blank_line();
}

/// Writes the check of a principal by the function `check`, before anything uses it.
fn write_principal_check(body: &mut GoWriter, contract: &str, check: &str) {
    body.line(&format!(
        "err = {contract}.CheckPrincipal({PRINCIPAL_VARIABLE}, func(at seampact.Cursor) {{ {check}(at) }})"
    ));
    write_return_on_error(body);
}

/// `codes` as the last arguments of a call.
fn code_arguments<'code>(codes: impl IntoIterator<Item = &'code str>) -> String {
    let mut arguments = String::new();

    for code in codes {
        arguments.push_str(", ");
        arguments.push_str(&string_literal(code));
    }

    arguments
}

fn named<'run>(
    hooks: &'run IndexMap<String, HookMethodNames>,
    kind: &str,
    id: &str,
) -> Result<&'run HookMethodNames, InternalError> {
    hooks.get(id).ok_or_else(|| nameless(kind, id))
}
