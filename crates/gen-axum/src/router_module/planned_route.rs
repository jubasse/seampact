//! What the router needs of one operation, and the refusal of the forms it does not serve yet.

use indexmap::IndexMap;
use seampact_code_model::{principal_schema, refuse_open_variant, refuse_restricted_items};
use seampact_family_rust::{
    HookMethodNames, HookRequest, OperationOutcomeNames, RustNames, ScopeValueNames,
    takes_input_rules,
};
use seampact_ir::{
    Access, ContractIr, Direction, HttpMethod, Idempotency, Identity, IdentityId, Operation,
    RefusedCredential, ValueSourceIn,
};
use seampact_plan::paging::paging_entry;
use seampact_plan::server_forms::{
    Delivery, FormArrival, FormRelease, OPERATION_FIX, PendingForm, Refusals, is_signed,
    refuse_after_one_zero_members, refuse_api_members, refuse_filtered_list,
    refuse_principal_bindings, refuse_waiting_members,
};
use seampact_target::IrLocation;

use super::access_steps::{AccessPlan, AccessStep};

/// The members the router has no step for yet that the other native targets refuse too.
const WAITING_MEMBERS: [FormRelease; 3] = [
    FormRelease {
        form: PendingForm::AbsoluteUrls,
        arrival: FormArrival::Later(Delivery::LaterRelease),
    },
    FormRelease {
        form: PendingForm::Relays,
        arrival: FormArrival::Later(Delivery::LaterRelease),
    },
    FormRelease {
        form: PendingForm::Deadline,
        arrival: FormArrival::Later(Delivery::Consumer),
    },
];

/// One operation, by the names its route calls.
pub(super) struct PlannedRoute<'run> {
    pub(super) id: &'run str,
    /// The path as the contract writes it.
    pub(super) path: &'run str,
    /// The method of the `MethodRouter` of axum that adds it.
    pub(super) method: &'static str,
    /// The function of the operation in every module.
    pub(super) function: &'run str,
    /// The start of the names of its tables.
    pub(super) table_prefix: String,
    pub(super) endpoints_trait: &'run str,
    pub(super) outcomes: &'run OperationOutcomeNames,
    pub(super) caller: Caller<'run>,
    /// The hooks asked after the authentication, in their order.
    pub(super) access_steps: Vec<AccessStep<'run>>,
    /// The hooks asked for the restricted members a valid body sends, in their order.
    pub(super) member_steps: Vec<AccessStep<'run>>,
    /// The hooks asked for the restricted members the handler's body has, in their order.
    pub(super) reply_steps: Vec<AccessStep<'run>>,
    /// The variables of the app's values of its scopes, which the handler is given.
    pub(super) scope_values: Vec<&'run str>,
    /// Whether the version the request changes comes in a header, read before the input is validated.
    pub(super) reads_version_header: bool,
    /// Whether a retry with the same idempotency key gets the reply of the first request.
    pub(super) is_idempotent: bool,
    /// Whose `Cache-Control` its successes have, none when they have no cache headers.
    pub(super) cached_for: Option<CachedCaller>,
    pub(super) takes_input_rules: bool,
    /// What a list with a limit serves in place of the one sent, or of none.
    pub(super) served_limit: Option<ServedLimit>,
}

/// The limit a list serves its handler and its page, where it is not the one sent.
pub(super) struct ServedLimit {
    /// The query parameter that carries the limit.
    pub(super) param: String,
    /// Served when none was sent.
    pub(super) default_limit: Option<i64>,
    /// Served for a larger one.
    pub(super) clamped_limit: Option<i64>,
}

impl PlannedRoute<'_> {
    /// Whether a later step reads the JSON of the principal: the idempotency key, or that of a bucket.
    pub(super) fn keeps_principal(&self) -> bool {
        self.is_idempotent
            || self
                .access_steps
                .iter()
                .any(AccessStep::counts_the_principal)
    }

    /// Whether a hook is asked between the answer of the handler and the reply.
    pub(super) fn asks_on_its_reply(&self) -> bool {
        self.reply_steps.iter().any(AccessStep::asks_its_hook)
    }

    /// Whether the reply of the handler's answer is made in a task of its own, so that a client that leaves while its
    /// hooks are asked does not make a retry run the handler again.
    pub(super) fn replies_in_a_task(&self) -> bool {
        self.is_idempotent && self.asks_on_its_reply()
    }
}

/// Who may call an operation.
pub(super) enum Caller<'run> {
    Anyone,
    Authenticated {
        hook: &'run HookMethodNames,
        /// The type of the principal.
        principal: &'run str,
        proof: Proof,
        guests: Guests,
    },
}

/// Which callers an operation takes for a guest, who has no principal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Guests {
    None,
    /// Those who bring no credentials.
    WithoutCredentials,
    /// Those too whose credentials the authenticate hook denies.
    WithoutValidCredentials,
}

/// The kind of caller a cached success is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CachedCaller {
    Anonymous,
    Identified,
    /// Known at each request: a guest or a caller with a principal.
    OfTheRequest,
}

impl CachedCaller {
    const fn of(caller: &Caller<'_>) -> Self {
        match caller {
            Caller::Anyone => Self::Anonymous,
            Caller::Authenticated {
                guests: Guests::None,
                ..
            } => Self::Identified,
            Caller::Authenticated { .. } => Self::OfTheRequest,
        }
    }
}

/// What an authenticate hook judges.
pub(super) enum Proof {
    Credentials,
    /// The bytes of the body, which a signature vouches for.
    RawBody,
}

/// Refuses the members of the api the router writes nothing of.
pub(super) fn refuse_waiting_api_members(ir: &ContractIr, refusals: &mut Refusals) {
    refuse_api_members(ir, &WAITING_MEMBERS, refusals);
}

/// The route of `operation`, none when a form or a name of it is refused.
pub(super) fn planned_route<'run>(
    ir: &'run ContractIr,
    names: &'run RustNames,
    questions: &IndexMap<String, HookRequest>,
    operation: &'run Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<PlannedRoute<'run>> {
    let is_served = refuse_waiting_forms(ir, operation, at, refusals);
    let method = routing_method(operation, at, refusals);

    if !is_served {
        return None;
    }

    // A name `RustNames` lacks was refused there.
    let id = operation.id.as_str();
    let endpoints = names
        .endpoints
        .iter()
        .find(|endpoints| endpoints.operations.contains(id))?;
    let caller = planned_caller(ir, names, operation, at, refusals)?;
    let cached_for = operation.cache.as_ref().map(|_| CachedCaller::of(&caller));
    let mut access = AccessPlan::new(ir, names, questions, operation, at, &caller);
    let mut access_steps = access.scopes(refusals)?;

    access_steps.extend(access.requirements(refusals)?);

    Some(PlannedRoute {
        id,
        path: &operation.path,
        method: method?,
        function: names.operation_functions.get(id)?,
        table_prefix: names.table_prefix(id)?,
        endpoints_trait: &endpoints.trait_name,
        outcomes: names.operation_outcomes.get(id)?,
        caller,
        access_steps,
        member_steps: access.field_rights(&Direction::Input, refusals)?,
        reply_steps: access.field_rights(&Direction::Output, refusals)?,
        scope_values: scope_value_names(names, operation)
            .map(|value| value.field.as_str())
            .collect(),
        reads_version_header: operation
            .concurrency
            .as_ref()
            .is_some_and(|concurrency| concurrency.version.r#in == ValueSourceIn::Header),
        is_idempotent: matches!(operation.idempotency, Some(Idempotency::Derived(_))),
        cached_for,
        takes_input_rules: takes_input_rules(operation),
        served_limit: served_limit(ir, operation, at, refusals),
    })
}

fn served_limit(
    ir: &ContractIr,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<ServedLimit> {
    let mut found = Vec::new();
    let paging = paging_entry(ir, operation, at, &mut found);

    refusals.add_at_free_places(found);

    let paging = paging?;

    if paging.default_limit.is_none() && paging.clamped_limit.is_none() {
        return None;
    }

    Some(ServedLimit {
        param: paging.limit_param?,
        default_limit: paging.default_limit,
        clamped_limit: paging.clamped_limit,
    })
}

/// The names of the app's value of each scope of `operation`, the outermost first.
pub(super) fn scope_value_names<'run>(
    names: &'run RustNames,
    operation: &'run Operation,
) -> impl Iterator<Item = &'run ScopeValueNames> {
    operation
        .scopes
        .iter()
        .filter_map(|scope| names.hooks.scope_values.get(scope.scope.as_str()))
}

/// Refuses the forms of `operation` the router has no step for, and answers whether it has none.
fn refuse_waiting_forms(
    ir: &ContractIr,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    let mut is_served = true;

    if matches!(operation.access, Access::Optional(_)) && is_signed(ir, operation) {
        refusals.waiting_with_fix(
            "access.optional.signed",
            "A signature a request may leave out",
            &at.below(&["access"]),
            Delivery::LaterRelease,
            OPERATION_FIX,
        );
        is_served = false;
    }

    let has_no_filter = refuse_filtered_list(operation, at, refusals);
    let has_no_waiting_member = refuse_waiting_members(&WAITING_MEMBERS, operation, at, refusals);
    let has_no_later_member = refuse_after_one_zero_members(operation, at, refusals);
    let has_no_binding = refuse_principal_bindings(operation, at, refusals);
    let has_no_unread_member = refuse_unread_members(ir, operation, at, refusals);

    refuse_tagged_retries(operation, at, refusals);

    is_served
        && has_no_filter
        && has_no_waiting_member
        && has_no_later_member
        && has_no_binding
        && has_no_unread_member
}

/// Refuses an idempotent operation with a tag: its store would keep the 304 of one request for the retry of another.
/// The compiler writes none, since it tags a `GET` only and gives a key to the other methods.
fn refuse_tagged_retries(operation: &Operation, at: &IrLocation, refusals: &mut Refusals) {
    let is_idempotent = matches!(operation.idempotency, Some(Idempotency::Derived(_)));
    let is_tagged = operation.cache.as_ref().is_some_and(|cache| cache.etag);

    if is_idempotent && is_tagged {
        refusals.waiting(
            "cache.etag.idempotency",
            "An ETag on an operation with an idempotency key",
            &at.below(&["cache", "etag"]),
            Delivery::Consumer,
        );
    }
}

/// Refuses each restricted member the router cannot look for or has no step for, and answers whether there is none.
fn refuse_unread_members(
    ir: &ContractIr,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> bool {
    let mut is_served = true;

    for (index, field_right) in operation.field_rights.iter().enumerate() {
        let at = at.below_index("fieldRights", index);

        if field_right.always.is_some() {
            refusals.waiting(
                "fieldRight.always",
                "A member an operation never sends",
                &at.below(&["always"]),
                Delivery::Consumer,
            );
            is_served = false;
        }

        match &field_right.direction {
            Direction::Input => {
                if !refuse_restricted_items(field_right, &at, refusals) {
                    continue;
                }
            }
            Direction::Unknown(unknown) => {
                refusals.unknown_value(&at.below(&["direction"]), unknown.as_str());
            }
            Direction::Output => {
                if !refuse_open_variant(ir, operation, field_right, &at, refusals) {
                    continue;
                }
            }
        }

        is_served = false;
    }

    is_served
}

/// The name axum gives the method of `operation`. Its `get` answers `HEAD` too.
fn routing_method(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<&'static str> {
    match &operation.method {
        HttpMethod::Get => Some("get"),
        HttpMethod::Post => Some("post"),
        HttpMethod::Put => Some("put"),
        HttpMethod::Patch => Some("patch"),
        HttpMethod::Delete => Some("delete"),
        HttpMethod::Unknown(unknown) => {
            refusals.unknown_value(&at.below(&["method"]), unknown.as_str());

            None
        }
    }
}

/// Who is a guest of an operation that lets a request leave its identity out.
fn planned_guests(
    on_refused: &RefusedCredential,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<Guests> {
    match on_refused {
        RefusedCredential::Anonymous => Some(Guests::WithoutValidCredentials),
        RefusedCredential::Reject => Some(Guests::WithoutCredentials),
        RefusedCredential::Unknown(unknown) => {
            refusals.unknown_value(&at.below(&["access", "onRefused"]), unknown.as_str());

            None
        }
    }
}

/// Who calls `operation`, none for an access or an identity the `contract` module refuses.
fn planned_caller<'run>(
    ir: &'run ContractIr,
    names: &'run RustNames,
    operation: &'run Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<Caller<'run>> {
    let (identity, guests): (&IdentityId, Guests) = match &operation.access {
        Access::Public(_) => return Some(Caller::Anyone),
        Access::Identity(access) => (&access.identity, Guests::None),
        Access::Optional(access) => (
            &access.identity,
            planned_guests(&access.on_refused, at, refusals)?,
        ),
        Access::Unknown(_) => return None,
    };
    let proof = match ir.identities.get(identity.as_str())? {
        Identity::Credential(_) => Proof::Credentials,
        Identity::Signed(_) => Proof::RawBody,
        Identity::Unknown(_) => return None,
    };
    let schema = principal_schema(ir, identity)?;

    Some(Caller::Authenticated {
        hook: names.hooks.identities.get(identity.as_str())?,
        principal: names.schema_types.get(schema.as_str())?,
        proof,
        guests,
    })
}
