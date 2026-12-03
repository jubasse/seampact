//! The query plan of an api over its linked client.

use std::collections::HashMap;

use seampact_ir::{ContractIr, Operation, OperationId};
use seampact_naming::{Role, derive_name};
use seampact_target::{
    ClientDescriptor, GenerateWarning, IrLocation, Refusal, Refused, TargetFailure,
    refuse_inconsistent_ir,
};

use super::next_page_rule::{NextPageOutcome, next_page_rule_of};
use super::{
    InfiniteQueryNames, NextPageRule, PlannedQueries, QueryForm, QueryNames, QueryOperation,
    QueryPlan,
};
use crate::client_filled_headers_of;
use crate::refusal_code;
use crate::target_options::InfiniteMode;
use crate::type_script_identifier::{internal_naming_error, type_script_identifier};

const OPTIONS_SUFFIX: &str = "Options";
const MUTATION_OPTIONS_SUFFIX: &str = "MutationOptions";
const INFINITE_SUFFIX: &str = "Infinite";
const HOOK_PREFIX: &str = "use";
const FACTORY_MEMBER_KEYS: &str = "keys";
const KEY_MEMBERS: [&str; 2] = ["all", "resource"];
const NOT_STORED_MS: i64 = 0;

/// The query plan of `ir` over its linked `client`, with an infinite query for each paged query
/// whose style allows one when `infinite` is on; a paged query whose style gives no next page
/// keeps its plain query, with a `paging.infinite.skipped` warning.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal at once: an operation the client has no method
/// for, two operations whose generated names collide. [`TargetFailure::Internal`] when the api's
/// name has no TypeScript identifier.
pub fn plan_queries(
    ir: &ContractIr,
    client: &ClientDescriptor,
    infinite: InfiniteMode,
) -> Result<PlannedQueries, TargetFailure> {
    let mut refusals: Vec<Refusal> = Vec::new();
    let mut warnings: Vec<GenerateWarning> = Vec::new();
    let mut factory_members = MemberNames::new("the factory's result");
    let mut key_members = MemberNames::new("`keys`");

    factory_members.claim(FACTORY_MEMBER_KEYS, None, &mut refusals);

    for member in KEY_MEMBERS {
        key_members.claim(member, None, &mut refusals);
    }

    let mut operations: Vec<QueryOperation> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let location = IrLocation::operation_location(index, operation.id.clone());
        let Some(client_operation) = client.operations.get(operation.id.as_str()) else {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::LINK_CLIENT_OPERATION_MISSING,
                "The client link has no method for this operation",
                &location,
            ));

            continue;
        };

        let planned = plan_operation(
            ir,
            operation,
            &client_operation.method,
            infinite,
            &location,
            &mut warnings,
        );

        claim_names(
            &planned,
            &location,
            &mut factory_members,
            &mut key_members,
            &mut refusals,
        );
        operations.push(planned);
    }

    if !refusals.is_empty() {
        return Err(Refused(refusals).into());
    }

    let mut resources: Vec<String> = operations
        .iter()
        .filter_map(|operation| operation.resource.clone())
        .collect();

    resources.sort_by(|left, right| seampact_js::cmp_utf16(left, right));
    resources.dedup();

    let api_name = derive_name(&ir.api.name.segments, Role::Schema, None)
        .map_err(|error| internal_naming_error(&error))?;

    Ok(PlannedQueries {
        plan: QueryPlan {
            api_name: type_script_identifier(&api_name)?,
            operations,
            resources,
        },
        warnings,
    })
}

fn plan_operation(
    ir: &ContractIr,
    operation: &Operation,
    base: &str,
    infinite: InfiniteMode,
    location: &IrLocation,
    warnings: &mut Vec<GenerateWarning>,
) -> QueryOperation {
    let form = if operation.safe {
        QueryForm::Query
    } else {
        QueryForm::Mutation
    };
    let next_page = if form == QueryForm::Query && infinite == InfiniteMode::On {
        next_page_of(ir, operation, location, warnings)
    } else {
        None
    };
    let filled = client_filled_headers_of(operation);

    QueryOperation {
        operation_id: operation.id.clone(),
        form,
        names: query_names(base, form, next_page.is_some()),
        resource: operation
            .resource
            .as_ref()
            .map(|resource| resource.r#type.clone()),
        filled_header_keys: filled.filled_header_keys,
        needs_timeout: filled.needs_timeout,
        idempotency_header_key: filled
            .idempotency
            .map(|idempotency| idempotency.header.to_lowercase()),
        freshness_ms: freshness_of(operation),
        next_page,
    }
}

fn next_page_of(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    warnings: &mut Vec<GenerateWarning>,
) -> Option<NextPageRule> {
    operation.paging.as_ref()?.style.as_ref()?;

    let reason = match next_page_rule_of(ir, operation) {
        NextPageOutcome::Ruled(rule) => return Some(rule),
        NextPageOutcome::Skipped(reason) => reason,
    };

    warnings.push(GenerateWarning {
        code: refusal_code::PAGING_INFINITE_SKIPPED.to_owned(),
        message: format!(
            "The operation '{}' gets no infinite query: {reason}; its plain query stays.",
            operation.id
        ),
        fix: "Load the next page with the plain query and the request's position parameter, or give the paging style a next-page fact.".to_owned(),
        operation: Some(operation.id.clone()),
        member: Some(location.below(&["paging"]).member),
    });

    None
}

fn query_names(base: &str, form: QueryForm, has_infinite: bool) -> QueryNames {
    let mut characters = base.chars();
    let pascal: String = characters
        .next()
        .map(|first| first.to_uppercase().chain(characters).collect())
        .unwrap_or_default();
    let hook = format!("{HOOK_PREFIX}{pascal}");
    let options_suffix = match form {
        QueryForm::Query => OPTIONS_SUFFIX,
        QueryForm::Mutation => MUTATION_OPTIONS_SUFFIX,
    };
    let infinite = has_infinite.then(|| InfiniteQueryNames {
        options: format!("{base}{INFINITE_SUFFIX}{OPTIONS_SUFFIX}"),
        hook: format!("{hook}{INFINITE_SUFFIX}"),
        key: format!("{base}{INFINITE_SUFFIX}"),
    });

    QueryNames {
        base: base.to_owned(),
        options: format!("{base}{options_suffix}"),
        hook,
        infinite,
    }
}

fn freshness_of(operation: &Operation) -> i64 {
    let Some(directives) = operation
        .cache
        .as_ref()
        .filter(|cache| !cache.no_store)
        .and_then(|cache| cache.directives.as_ref())
    else {
        return NOT_STORED_MS;
    };

    if directives.no_cache {
        NOT_STORED_MS
    } else {
        directives.max_age_ms
    }
}

fn claim_names(
    operation: &QueryOperation,
    location: &IrLocation,
    factory_members: &mut MemberNames,
    key_members: &mut MemberNames,
    refusals: &mut Vec<Refusal>,
) {
    let names = &operation.names;

    factory_members.claim(&names.options, Some(location), refusals);
    factory_members.claim(&names.hook, Some(location), refusals);

    if operation.form == QueryForm::Query {
        key_members.claim(&names.base, Some(location), refusals);
    }

    let Some(infinite) = &names.infinite else {
        return;
    };

    factory_members.claim(&infinite.options, Some(location), refusals);
    factory_members.claim(&infinite.hook, Some(location), refusals);
    key_members.claim(&infinite.key, Some(location), refusals);
}

/// The names one scope holds; a second claim of a name is refused, naming both operations.
struct MemberNames {
    owner: String,
    // The operation that claimed each member; `None` for a member every factory has.
    claimed: HashMap<String, Option<OperationId>>,
}

impl MemberNames {
    fn new(owner: &str) -> Self {
        Self {
            owner: owner.to_owned(),
            claimed: HashMap::new(),
        }
    }

    fn claim(&mut self, member: &str, location: Option<&IrLocation>, refusals: &mut Vec<Refusal>) {
        let Some(first) = self.claimed.get(member) else {
            self.claimed.insert(
                member.to_owned(),
                location.and_then(|at| at.operation.clone()),
            );

            return;
        };

        let first_owner = first.as_ref().map_or_else(
            || "a member every factory has".to_owned(),
            |operation| format!("the operation '{operation}'"),
        );
        let operation = location.and_then(|at| at.operation.clone());
        let operation_text = operation.as_ref().map_or("", |id| id.as_str());

        refusals.push(
            Refusal::new(
                refusal_code::NAMES_COLLISION,
                format!(
                    "The name '{member}' of {}, for the operation '{operation_text}', is already the name of {first_owner}.",
                    self.owner
                ),
                "Rename one of the two operations in the contract so that their generated names differ.",
            )
            .with_member(location.map_or("", |at| at.member.as_str()))
            .with_operation(operation),
        );
    }
}
