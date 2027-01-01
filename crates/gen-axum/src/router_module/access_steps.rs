//! The hooks a route asks between the authentication and the input: its scopes, the outermost first, then its rights and
//! rules in their declared order; those it asks once the input is valid, for the restricted members of the body; and those
//! it asks once the handler answered, for the restricted members of the reply.

use indexmap::IndexMap;
use seampact_code_model::{AskedCallers, asked_callers, is_nullable, principal_schema};
use seampact_family_rust::{
    HookMethodNames, HookRequest, HookRequestField, HookValue, RustNames, RustWriter,
    field_right_params_table, requirement_params_table, string_literal,
};
use seampact_ir::{
    Access, BucketId, ContractIr, Direction, FieldRight, Operation, OperationScope, Property,
    Requirement, RightId, RuleRequirement, Schema, TypeUse, ValueSource, ValueSourceIn,
};
use seampact_plan::refusal_code::BUCKET_UNDECLARED;
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::IrLocation;

use super::Bounds;
use super::asked_bucket::{AskedBucket, BUCKET_FIELD, CountedValue};
use super::planned_route::{Caller, Guests, PlannedRoute};
use super::route_steps::write_question;

/// The fields of each question that are the same on every route.
const SHARED_FIELDS: [&str; 2] = ["operation", "request"];
const PRINCIPAL_FIELD: &str = "principal";
const SUBJECT_FIELD: &str = "subject_id";
const PARAMS_FIELD: &str = "params";
const PROOF_FIELD: &str = "proof";
const PURPOSE_FIELD: &str = "purpose";
/// The purpose of a right the operation itself asks.
const ROUTE_PURPOSE: &str = "Purpose::Route";
/// The statement that removes the member of an object from the reply.
const HIDDEN_MEMBER: &str = "reply_body.hide(&holder);";
const QUESTION_FIELD_MISSING: &str = "hook.question.missing";

/// One hook, asked with what the steps before it gave.
pub(super) struct AccessStep<'run> {
    hook: &'run HookMethodNames,
    /// The table of the parameters the contract gives where it asks.
    params: Option<String>,
    /// The variables read from the request for the question, each with the function that reads it.
    reads: Vec<(String, String)>,
    /// The bucket a throttle rule counts the request in.
    bucket: Option<AskedBucket<'run>>,
    /// The fields of the question, but for those every question has.
    fields: Vec<(String, String)>,
    answer: HookAnswer<'run>,
}

/// What a route does with the answer of a hook.
enum HookAnswer<'run> {
    /// It keeps the app's value in this variable.
    Kept(&'run str),
    /// It only lets the request through.
    LetsThrough,
    /// It lets through a request that sends the member at this pointer, and is asked for no other.
    LetsMemberThrough(&'run str),
    /// It lets this member of the reply out, and is asked for each object that has it.
    LetsMemberOut(RepliedMember<'run>),
}

/// A restricted member of the reply.
#[derive(Clone, Copy)]
struct RepliedMember<'run> {
    schema: &'run str,
    /// Where it is in a value of `schema`.
    pointer: &'run str,
    /// The member beside it that holds the id its right is asked of.
    subject: Option<&'run str>,
    asked_callers: AskedCallers,
    /// Whether the guest is turned away by taking the principal the question needs.
    takes_the_principal: bool,
}

/// A right as the contract asks it, for the operation or for a member of its body.
struct AskedRight<'run> {
    id: &'run RightId,
    subject: Option<&'run ValueSource>,
    /// The table of its parameters.
    params: Option<String>,
    /// Why it is asked: a value, or the variable that holds one.
    purpose: &'static str,
    answer: HookAnswer<'run>,
    at: IrLocation,
}

/// What the steps of one operation are planned from.
pub(super) struct AccessPlan<'run, 'plan> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    questions: &'plan IndexMap<String, HookRequest>,
    operation: &'run Operation,
    at: &'plan IrLocation,
    /// The variables of the route a question may borrow, by the field that takes each.
    locals: IndexMap<String, HookValue>,
}

impl<'run, 'plan> AccessPlan<'run, 'plan> {
    pub(super) fn new(
        ir: &'run ContractIr,
        names: &'run RustNames,
        questions: &'plan IndexMap<String, HookRequest>,
        operation: &'run Operation,
        at: &'plan IrLocation,
        caller: &Caller<'_>,
    ) -> Self {
        let mut locals = IndexMap::new();

        if let Caller::Authenticated { guests, .. } = caller {
            let variable = PRINCIPAL_FIELD.to_owned();
            let principal = if *guests == Guests::None {
                HookValue::Owned(variable)
            } else {
                HookValue::Optional(variable)
            };

            locals.insert(PRINCIPAL_FIELD.to_owned(), principal);
        }

        Self {
            ir,
            names,
            questions,
            operation,
            at,
            locals,
        }
    }

    /// The steps that resolve the scopes of the operation; none for one refused elsewhere.
    pub(super) fn scopes(&mut self, refusals: &mut Refusals) -> Option<Vec<AccessStep<'run>>> {
        let operation = self.operation;

        operation
            .scopes
            .iter()
            .enumerate()
            .map(|(index, scope)| {
                let at = self.at.below_index("scopes", index);

                self.scope(scope, &at, refusals)
            })
            .collect()
    }

    fn scope(
        &mut self,
        scope: &'run OperationScope,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<AccessStep<'run>> {
        let id = scope.scope.as_str();
        let hook = self.names.hooks.scopes.get(id)?;
        let answer = self.names.hooks.scope_values.get(id)?.field.as_str();
        let id_local = scope_id_local(answer);

        // The `hooks` module refuses an id read from elsewhere.
        if scope.source.r#in != ValueSourceIn::Path {
            return None;
        }

        let reads = vec![(
            id_local.clone(),
            self.path_reader(scope.source.name.as_deref()?)?,
        )];
        let fields = self.question(hook, &[("id", HookValue::Owned(id_local))], at, refusals)?;

        self.locals
            .insert(answer.to_owned(), HookValue::Owned(answer.to_owned()));

        Some(AccessStep {
            hook,
            params: None,
            reads,
            bucket: None,
            fields,
            answer: HookAnswer::Kept(answer),
        })
    }

    /// The steps that ask the rights and rules of the operation, once its scopes are resolved; none when one is refused.
    pub(super) fn requirements(&self, refusals: &mut Refusals) -> Option<Vec<AccessStep<'run>>> {
        let prefix = self.names.table_prefix(self.operation.id.as_str())?;

        self.operation
            .requires
            .iter()
            .enumerate()
            .map(|(index, requirement)| match requirement {
                Requirement::Right(right) => self.right(
                    AskedRight {
                        id: &right.right,
                        subject: right.subject.as_ref().map(|subject| &subject.source),
                        params: right
                            .params
                            .is_some()
                            .then(|| requirement_params_table(&prefix, index)),
                        purpose: ROUTE_PURPOSE,
                        answer: HookAnswer::LetsThrough,
                        at: self.at.below_index("requires", index),
                    },
                    refusals,
                ),
                Requirement::Rule(rule) => self.rule(
                    rule,
                    rule.params
                        .is_some()
                        .then(|| requirement_params_table(&prefix, index)),
                    &self.at.below_index("requires", index),
                    refusals,
                ),
                // The `hooks` module refuses it.
                Requirement::Unknown(_) => None,
            })
            .collect()
    }

    /// The steps that ask the right of each restricted member of the request or of the reply, by `direction`; none when
    /// one is refused.
    pub(super) fn field_rights(
        &self,
        direction: &Direction,
        refusals: &mut Refusals,
    ) -> Option<Vec<AccessStep<'run>>> {
        let prefix = self.names.table_prefix(self.operation.id.as_str())?;

        self.operation
            .field_rights
            .iter()
            .enumerate()
            .filter(|(_, field_right)| field_right.direction == *direction)
            .map(|(index, field_right)| {
                let answer = self.field_right_answer(field_right);

                if let HookAnswer::LetsMemberOut(RepliedMember {
                    asked_callers: AskedCallers::Nobody,
                    ..
                }) = answer
                {
                    return Some(AccessStep {
                        hook: self.names.hooks.rights.get(field_right.right.as_str())?,
                        params: None,
                        reads: Vec::new(),
                        bucket: None,
                        fields: Vec::new(),
                        answer,
                    });
                }

                let asked = AskedRight {
                    id: &field_right.right,
                    subject: field_right.subject.as_ref().map(|subject| &subject.source),
                    params: field_right
                        .params
                        .is_some()
                        .then(|| field_right_params_table(&prefix, index)),
                    purpose: PURPOSE_FIELD,
                    answer,
                    at: self.at.below_index("fieldRights", index),
                };

                self.right(asked, refusals)
            })
            .collect()
    }

    /// What the route does with the answer of the right of `field_right`.
    fn field_right_answer(&self, field_right: &'run FieldRight) -> HookAnswer<'run> {
        if field_right.direction != Direction::Output {
            return HookAnswer::LetsMemberThrough(&field_right.pointer);
        }

        let source = field_right.subject.as_ref().map(|subject| &subject.source);

        HookAnswer::LetsMemberOut(RepliedMember {
            schema: field_right.schema.as_str(),
            pointer: &field_right.pointer,
            subject: source
                .filter(|source| source.r#in == ValueSourceIn::HolderField)
                .and_then(|source| source.name.as_deref()),
            asked_callers: asked_callers(self.ir, self.operation, field_right),
            takes_the_principal: false,
        })
    }

    fn right(&self, asked: AskedRight<'run>, refusals: &mut Refusals) -> Option<AccessStep<'run>> {
        let hook = self.names.hooks.rights.get(asked.id.as_str())?;
        let mut own = vec![(PURPOSE_FIELD, HookValue::Owned(asked.purpose.to_owned()))];
        let mut reads = Vec::new();

        if let Some(source) = asked.subject
            && self.is_asked_with(hook, SUBJECT_FIELD)
        {
            let is_beside_the_member = matches!(
                asked.answer,
                HookAnswer::LetsMemberOut(RepliedMember {
                    subject: Some(_),
                    ..
                })
            );
            let value = if is_beside_the_member {
                self.replied_subject(hook, &asked.at, refusals)?
            } else {
                self.subject(source, &asked.at, &mut reads, refusals)?
            };

            own.push((SUBJECT_FIELD, value));
        }

        let answer = match asked.answer {
            HookAnswer::LetsMemberOut(member)
                if member.asked_callers == AskedCallers::WithPrincipal
                    && self
                        .question_field(hook, PRINCIPAL_FIELD)
                        .is_some_and(HookRequestField::is_always_there) =>
            {
                own.push((
                    PRINCIPAL_FIELD,
                    HookValue::Borrowed(PRINCIPAL_FIELD.to_owned()),
                ));

                HookAnswer::LetsMemberOut(RepliedMember {
                    takes_the_principal: true,
                    ..member
                })
            }
            answer => answer,
        };
        let step = self.requirement(hook, asked.params, own, reads, &asked.at, refusals)?;

        Some(AccessStep { answer, ..step })
    }

    fn rule(
        &self,
        rule: &'run RuleRequirement,
        params: Option<String>,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<AccessStep<'run>> {
        let id = rule.rule.as_str();
        let hook = self.names.hooks.rules.get(id)?;
        let mut own = Vec::new();
        let mut reads = Vec::new();

        if let Some(proof) = &self.ir.rules.get(id)?.proof
            && let Some(input) = &self.operation.input
            && let Some(declared) = input
                .proofs
                .iter()
                .flatten()
                .find(|declared| declared.name == proof.name)
        {
            let inputs = self.input_type()?;
            let variable = PROOF_FIELD.to_owned();

            reads.push((
                variable.clone(),
                format!("{inputs}::{}", hook.proof_reader()),
            ));
            own.push((
                PROOF_FIELD,
                if is_nullable(&declared.schema) {
                    HookValue::Optional(variable)
                } else {
                    HookValue::Owned(variable)
                },
            ));
        }

        let bucket = match &rule.bucket {
            Some(id) => {
                let variable = BUCKET_FIELD.to_owned();

                own.push((BUCKET_FIELD, HookValue::Owned(variable)));
                Some(self.bucket(id, &at.below(&["bucket"]), refusals)?)
            }
            None => None,
        };
        let step = self.requirement(hook, params, own, reads, at, refusals)?;

        Some(AccessStep { bucket, ..step })
    }

    /// The bucket `id`, which a rule names at `at`; none when it is not declared or a value of its key is refused.
    fn bucket(
        &self,
        id: &BucketId,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<AskedBucket<'run>> {
        let Some(declared) = self.ir.buckets.get(id.as_str()) else {
            refusals.inconsistent(
                BUCKET_UNDECLARED,
                &format!("The bucket '{id}' is not declared"),
                at,
            );

            return None;
        };
        let mut counted = Vec::with_capacity(declared.key.len());

        for source in &declared.key {
            let Some(value) = self.counted_value(source) else {
                refusals.waiting(
                    "bucket.key",
                    &format!(
                        "The bucket '{}', whose key counts '{}' of '{}',",
                        declared.id,
                        source.name.as_deref().unwrap_or_default(),
                        source.r#in
                    ),
                    at,
                    Delivery::Consumer,
                );

                return None;
            };

            counted.push(value);
        }

        Some(AskedBucket {
            api: &self.ir.api.id,
            declared,
            counted,
        })
    }

    /// Where a value of a bucket's key comes from; none for a source the route does not have, or for a value whose JSON
    /// could differ from the one the other servers count.
    fn counted_value(&self, source: &'run ValueSource) -> Option<CountedValue<'run>> {
        let name = source.name.as_deref()?;

        match &source.r#in {
            ValueSourceIn::Path => Some(CountedValue::Path {
                name,
                reader: self.path_reader(name)?,
            }),
            ValueSourceIn::Scope => {
                let scope = self
                    .operation
                    .scopes
                    .iter()
                    .find(|scope| scope.scope.as_str() == name)?;

                Some(CountedValue::ScopeId {
                    parameter: scope.source.name.as_deref()?,
                })
            }
            ValueSourceIn::Principal => self.counted_member(name),
            ValueSourceIn::Query
            | ValueSourceIn::Header
            | ValueSourceIn::Body
            | ValueSourceIn::HolderField
            | ValueSourceIn::Host
            | ValueSourceIn::Subdomain
            | ValueSourceIn::Address
            | ValueSourceIn::Resolver
            | ValueSourceIn::Unknown(_) => None,
        }
    }

    /// The member `name` of the principal, as a bucket counts it; none for a public operation, and for a value whose
    /// members have an order.
    fn counted_member(&self, name: &'run str) -> Option<CountedValue<'run>> {
        let is_countable = matches!(
            self.declared_member(name)?.r#type,
            TypeUse::Scalar(_) | TypeUse::Enum(_)
        );

        match &self.operation.access {
            Access::Identity(_) => is_countable.then_some(CountedValue::Principal { member: name }),
            Access::Optional(_) => {
                is_countable.then_some(CountedValue::PrincipalOrGuest { member: name })
            }
            Access::Public(_) | Access::Unknown(_) => None,
        }
    }

    /// The member `name` of the schema of the principal.
    fn declared_member(&self, name: &str) -> Option<&'run Property> {
        let identity = match &self.operation.access {
            Access::Identity(access) => &access.identity,
            Access::Optional(access) => &access.identity,
            Access::Public(_) | Access::Unknown(_) => return None,
        };
        let id = principal_schema(self.ir, identity)?.as_str();
        let Some(Schema::Object(principal)) = self.ir.schemas.get(id) else {
            return None;
        };

        principal
            .properties
            .iter()
            .find(|property| property.name == name)
    }

    fn requirement(
        &self,
        hook: &'run HookMethodNames,
        params: Option<String>,
        mut own: Vec<(&str, HookValue)>,
        reads: Vec<(String, String)>,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<AccessStep<'run>> {
        if params.is_some() {
            own.push((PARAMS_FIELD, HookValue::Borrowed(PARAMS_FIELD.to_owned())));
        }

        let fields = self.question(hook, &own, at, refusals)?;

        Some(AccessStep {
            hook,
            params,
            reads,
            bucket: None,
            fields,
            answer: HookAnswer::LetsThrough,
        })
    }

    /// The id a right is asked of, from `source`, for the requirement at `at`; what it reads is added to `reads`.
    fn subject(
        &self,
        source: &ValueSource,
        at: &IrLocation,
        reads: &mut Vec<(String, String)>,
        refusals: &mut Refusals,
    ) -> Option<HookValue> {
        let name = source.name.as_deref().unwrap_or_default();
        let source_at = at.below(&["subject", "source", "in"]);
        let value = match &source.r#in {
            ValueSourceIn::Path => self.path_reader(name).map(|reader| {
                reads.push((SUBJECT_FIELD.to_owned(), reader));

                SUBJECT_FIELD.to_owned()
            }),
            ValueSourceIn::Scope => self
                .names
                .hooks
                .scope_values
                .get(name)
                .filter(|value| self.locals.contains_key(&value.field))
                .map(|value| scope_id_local(&value.field)),
            ValueSourceIn::Principal => self.principal_member(name),
            ValueSourceIn::Query
            | ValueSourceIn::Header
            | ValueSourceIn::Body
            | ValueSourceIn::HolderField => None,
            // The `hooks` module refuses them.
            ValueSourceIn::Host
            | ValueSourceIn::Subdomain
            | ValueSourceIn::Address
            | ValueSourceIn::Resolver
            | ValueSourceIn::Unknown(_) => return None,
        };

        if value.is_none() {
            refusals.waiting(
                "right.subject.source",
                &format!(
                    "The subject of a right read from '{name}' of '{}'",
                    source.r#in
                ),
                &source_at,
                Delivery::Consumer,
            );
        }

        value.map(HookValue::Owned)
    }

    /// The id a right is asked of when it is beside the restricted member of a reply, for the requirement at `at`; none
    /// for a hook that takes no text, since only a text is read there.
    fn replied_subject(
        &self,
        hook: &HookMethodNames,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<HookValue> {
        if self
            .question_field(hook, SUBJECT_FIELD)
            .is_some_and(HookRequestField::is_text)
        {
            return Some(HookValue::Borrowed(SUBJECT_FIELD.to_owned()));
        }

        refusals.waiting(
            "fieldRight.subject.type",
            "A right on a member of a reply, asked of an id that is no text,",
            &at.below(&["subject"]),
            Delivery::Consumer,
        );

        None
    }

    /// The member `name` of the principal; none when the caller may have no value for it.
    fn principal_member(&self, name: &str) -> Option<String> {
        // The principal of an optional access may be absent.
        let Access::Identity(access) = &self.operation.access else {
            return None;
        };
        let id = principal_schema(self.ir, &access.identity)?.as_str();
        let member = self.declared_member(name)?;
        let is_always_there =
            !member.optional && member.default.is_none() && !is_nullable(&member.r#type);
        let field = self.names.fields.get(id)?.get(name)?;

        is_always_there.then(|| format!("{PRINCIPAL_FIELD}.{field}"))
    }

    /// Whether the question to `hook` has the field `name`.
    fn is_asked_with(&self, hook: &HookMethodNames, name: &str) -> bool {
        self.question_field(hook, name).is_some()
    }

    /// The field `name` of the question to `hook`.
    fn question_field(
        &self,
        hook: &HookMethodNames,
        name: &str,
    ) -> Option<&'plan HookRequestField> {
        self.questions
            .get(&hook.request)?
            .fields()
            .iter()
            .find(|field| field.name() == name)
    }

    /// The type of the operation's whole input.
    fn input_type(&self) -> Option<String> {
        let inputs = self
            .names
            .operation_inputs
            .get(self.operation.id.as_str())?;

        Some(format!("operations::{}", inputs.input))
    }

    /// The function that reads the path parameter `name` alone.
    fn path_reader(&self, name: &str) -> Option<String> {
        let inputs = self
            .names
            .operation_inputs
            .get(self.operation.id.as_str())?;
        let path = inputs.path.as_ref()?;

        Some(format!(
            "operations::{}::{}",
            path.type_name,
            path.reader_of(name)?
        ))
    }

    /// The fields of the question to `hook`, from `own`, the variables of this question alone, and those of the route.
    fn question(
        &self,
        hook: &HookMethodNames,
        own: &[(&str, HookValue)],
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Option<Vec<(String, String)>> {
        let mut fields = Vec::new();

        for field in self.questions.get(&hook.request)?.fields() {
            let name = field.name();

            if SHARED_FIELDS.contains(&name) {
                continue;
            }

            let given = own
                .iter()
                .find_map(|(own_name, value)| (*own_name == name).then_some(value))
                .or_else(|| self.locals.get(name));
            let Some(value) = field.value_of(given) else {
                refusals.inconsistent(
                    QUESTION_FIELD_MISSING,
                    &format!("Nothing gives the '{name}' the hook '{}' asks", hook.method),
                    at,
                );

                return None;
            };

            fields.push((name.to_owned(), value));
        }

        Some(fields)
    }
}

/// The variable of a scope's id, beside `field`, the one of the app's value.
fn scope_id_local(field: &str) -> String {
    format!("{field}_id")
}

impl AccessStep<'_> {
    /// Whether the step asks its hook for any caller.
    pub(super) fn asks_its_hook(&self) -> bool {
        self.replied_callers() != Some(AskedCallers::Nobody)
    }

    /// The callers the right on a member of the reply is asked for; none for another step.
    fn replied_callers(&self) -> Option<AskedCallers> {
        match &self.answer {
            HookAnswer::LetsMemberOut(member) => Some(member.asked_callers),
            _ => None,
        }
    }

    /// Whether the step reads the variable `name` of the route.
    pub(super) fn reads_variable(&self, name: &str) -> bool {
        let looks_for_a_guest = self.replied_callers() == Some(AskedCallers::WithPrincipal);

        if looks_for_a_guest && name == PRINCIPAL_FIELD {
            return true;
        }

        self.fields.iter().any(|(_, value)| {
            value
                .split(|character: char| !character.is_alphanumeric() && character != '_')
                .any(|word| word == name)
        })
    }

    /// Whether the hook is asked with a bucket keyed on the caller.
    pub(super) fn counts_the_principal(&self) -> bool {
        self.bucket
            .as_ref()
            .is_some_and(AskedBucket::counts_the_principal)
    }

    pub(super) fn write(&self, steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
        match self.answer {
            HookAnswer::Kept(answer) => {
                self.write_question(steps, route, bounds);
                steps.binding(answer, "answer.into_result()?");
            }
            HookAnswer::LetsThrough => {
                self.write_question(steps, route, bounds);
                steps.line("answer.into_result()?;");
            }
            HookAnswer::LetsMemberThrough(pointer) => {
                let pointer = string_literal(pointer);

                steps.block(&format!("if request.sends_member({pointer})"), |sent| {
                    write_member_purpose(sent, &pointer, "Input");
                    self.write_question(sent, route, bounds);
                    sent.call(
                        "operation.check_restricted_field(",
                        &[pointer.clone(), "answer".to_owned()],
                        ")?;",
                    );
                });
            }
            HookAnswer::LetsMemberOut(member) => {
                self.write_replied_member(steps, route, bounds, member);
            }
        }

        steps.blank_line();
    }

    /// Writes the question of the right on `member` for each object of `reply_body` that has it. One without the id its
    /// right is asked of loses the member, as does each object for a caller the right is not asked for.
    fn write_replied_member(
        &self,
        steps: &mut RustWriter,
        route: &PlannedRoute<'_>,
        bounds: &Bounds,
        member: RepliedMember<'_>,
    ) {
        let pointer = string_literal(member.pointer);

        steps.call_after(
            "let holders =",
            "reply_body.holders(",
            &[string_literal(member.schema), pointer.clone()],
            ");",
        );
        steps.blank_line();
        steps.block("for holder in holders", |asked| {
            match member.asked_callers {
                AskedCallers::All => {}
                AskedCallers::WithPrincipal => {
                    if member.takes_the_principal {
                        asked.line(&format!(
                            "let Some({PRINCIPAL_FIELD}) = {PRINCIPAL_FIELD}.as_ref() else {{"
                        ));
                        asked.indented(write_hidden_member);
                        asked.line("};");
                    } else {
                        asked.block(
                            &format!("if {PRINCIPAL_FIELD}.is_none()"),
                            write_hidden_member,
                        );
                    }

                    asked.blank_line();
                }
                AskedCallers::Nobody => {
                    asked.line(HIDDEN_MEMBER);

                    return;
                }
            }

            if let Some(subject) = member.subject {
                asked.call_after(
                    &format!("let {SUBJECT_FIELD} ="),
                    "reply_body.subject(",
                    &["&holder".to_owned(), string_literal(subject)],
                    ");",
                );
                asked.blank_line();
                asked.line(&format!(
                    "let Some({SUBJECT_FIELD}) = {SUBJECT_FIELD} else {{"
                ));
                asked.indented(write_hidden_member);
                asked.line("};");
            }

            write_member_purpose(asked, &pointer, "Output");
            self.write_question(asked, route, bounds);
            asked.line("reply_body.settle(&holder, answer)?;");
        });
    }

    /// Writes the call of the hook, with what it is asked read before it.
    fn write_question(&self, steps: &mut RustWriter, route: &PlannedRoute<'_>, bounds: &Bounds) {
        if let Some(table) = &self.params {
            steps.binding(PARAMS_FIELD, &format!("contract::{table}.get()?"));
        }

        for (local, reader) in &self.reads {
            steps.call_after(
                &format!("let {local} ="),
                &format!("{reader}("),
                &["&request".to_owned()],
                ")?;",
            );
        }

        if let Some(bucket) = &self.bucket {
            bucket.write(steps);
        }

        write_question(steps, route, bounds, self.hook, &self.fields);
    }
}

/// Writes the end of the turn of an object that loses its member, and nothing is asked.
fn write_hidden_member(hidden: &mut RustWriter) {
    hidden.line(HIDDEN_MEMBER);
    hidden.blank_line();
    hidden.line("continue;");
}

/// Writes the variable that tells a hook it is asked for the member at `pointer`, a literal, of the body `direction` names.
fn write_member_purpose(steps: &mut RustWriter, pointer: &str, direction: &str) {
    steps.line(&format!("let {PURPOSE_FIELD} = Purpose::Field {{"));
    steps.indented(|fields| {
        fields.struct_field("pointer", pointer);
        fields.line(&format!("direction: FieldDirection::{direction},"));
    });
    steps.line("};");
}
