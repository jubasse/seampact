//! The Go names of the hooks of an api: a method and its request per identity, right, rule and scope its operations use.

use indexmap::{IndexMap, IndexSet};
use seampact_code_model::{
    RequirementMember, identity_of, requirement_declarations, scope_ids, split_wire_name,
};
use seampact_ir::{ContractIr, IdentityId, Name};
use seampact_naming::{IdentifierOptions, Role};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::name_scope::{NameScope, wire_identifier};
use crate::operation_names::SCOPE_KIND;
use crate::refusal_code::NAME_COLLISION;

const HOOK_KIND: &str = "hook";
/// The end of the type of what a hook is asked.
const REQUEST_SUFFIX: &str = "Request";

/// The field of a request that holds the id of the operation.
pub(crate) const OPERATION_FIELD: &str = "Operation";
/// The field of a request that holds the id of a scope to resolve.
pub(crate) const ID_FIELD: &str = "ID";
/// The field of a request that holds the caller.
pub(crate) const PRINCIPAL_FIELD: &str = "Principal";
/// The field of a request that holds the parameters the contract gives where it asks.
pub(crate) const PARAMS_FIELD: &str = "Params";
/// The field of a request that holds the id of the resource a right is asked on.
pub(crate) const SUBJECT_ID_FIELD: &str = "SubjectID";
/// The field of a request that tells why a right is asked.
pub(crate) const PURPOSE_FIELD: &str = "Purpose";
/// The field of a request that holds the proof a rule checks.
pub(crate) const PROOF_FIELD: &str = "Proof";
/// The field of a request that holds the bucket a rule counts in.
pub(crate) const BUCKET_FIELD: &str = "Bucket";

/// The fields a request may hold beside its scopes. No scope takes one, even where the request lacks it, so that giving
/// a rule a proof breaks no name.
const FIELDS_BESIDE_SCOPES: [&str; 8] = [
    OPERATION_FIELD,
    ID_FIELD,
    PRINCIPAL_FIELD,
    PARAMS_FIELD,
    SUBJECT_ID_FIELD,
    PURPOSE_FIELD,
    PROOF_FIELD,
    BUCKET_FIELD,
];

/// The names of the hooks of an api, which are those its operations use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HookNames {
    /// The hook that authenticates each identity, by identity id.
    pub identities: IndexMap<String, HookMethodNames>,
    /// The hook that decides each right, by right id.
    pub rights: IndexMap<String, HookMethodNames>,
    /// The hook that decides each rule, by rule id.
    pub rules: IndexMap<String, HookMethodNames>,
    /// The hook that resolves each scope, by scope id.
    pub scopes: IndexMap<String, HookMethodNames>,
    /// The field of each resolved scope in the requests of the hooks asked after it, by scope id.
    pub scope_fields: IndexMap<String, String>,
}

/// The names of one hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookMethodNames {
    /// The method of the interface.
    pub method: String,
    /// The type of what it is asked.
    pub request: String,
}

impl HookNames {
    /// Whether the operations use no hook.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        [&self.identities, &self.rights, &self.rules, &self.scopes]
            .into_iter()
            .all(IndexMap::is_empty)
    }
}

/// The names of the hooks of `ir`, whose requests are taken from `server`, the scope of their package. A hook with a
/// refused name is left out.
pub(crate) fn hook_names(
    ir: &ContractIr,
    options: &IdentifierOptions,
    server: &mut NameScope,
    refusals: &mut Refusals,
) -> Result<HookNames, TargetFailure> {
    let mut names = HookNames::default();
    let used_identities: IndexSet<&str> = ir
        .operations
        .iter()
        .filter_map(identity_of)
        .map(IdentityId::as_str)
        .collect();
    let used_scopes: IndexSet<&str> = ir.operations.iter().flat_map(scope_ids).collect();
    let mut add = |hooks: &mut IndexMap<String, HookMethodNames>, hook: &NamedHook<'_>| {
        let written = hook.names(options, server, refusals)?;

        if let Some(written) = written {
            hooks.insert(hook.id.to_owned(), written);
        }

        Ok::<(), TargetFailure>(())
    };

    for id in ir.identities.keys() {
        if used_identities.contains(id.as_str()) {
            let hook = NamedHook::new(&["authenticate"], "identities", id.as_str());

            add(&mut names.identities, &hook)?;
        }
    }

    for asked in requirement_declarations(ir) {
        let id = asked.name.as_str();
        let member = asked.member.as_str();

        match asked.member {
            RequirementMember::Rights => {
                let right = ir.rights.get(id);
                let hook = NamedHook {
                    code_name: right.and_then(|right| right.code_name.as_ref()),
                    ..NamedHook::new(&["decide", "right"], member, id)
                };

                add(&mut names.rights, &hook)?;
            }
            RequirementMember::Rules => {
                let hook = NamedHook::new(&["decide", "rule"], member, id);

                add(&mut names.rules, &hook)?;
            }
        }
    }

    for id in ir.scopes.keys() {
        if used_scopes.contains(id.as_str()) {
            let hook = NamedHook::new(&["resolve"], "scopes", id.as_str());

            add(&mut names.scopes, &hook)?;
        }
    }

    names.scope_fields = scope_fields(options, &names.scopes, refusals)?;

    Ok(names)
}

/// The field of each of `scopes`; one a request has for something else is refused.
fn scope_fields(
    options: &IdentifierOptions,
    scopes: &IndexMap<String, HookMethodNames>,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, String>, TargetFailure> {
    let mut fields = IndexMap::new();

    for id in scopes.keys() {
        let at = IrLocation::root().below(&["scopes", id]);
        let segments = split_wire_name(id)?;
        let written = wire_identifier(
            options,
            SCOPE_KIND,
            id,
            segments,
            Role::Member,
            &at,
            refusals,
        )?;
        let Some(field) = written else {
            continue;
        };

        if FIELDS_BESIDE_SCOPES.contains(&field.as_str()) {
            refusals.add(
                NAME_COLLISION,
                format!(
                    "The scope at {} gives the Go name '{field}', which the requests of the hooks keep for a field of \
                     their own.",
                    at.member
                ),
                "Rename the scope in the contract.",
                &at,
            );

            continue;
        }

        fields.insert(id.clone(), field);
    }

    Ok(fields)
}

/// A declaration of the contract the app answers for.
struct NamedHook<'run> {
    /// The words before the declaration's own.
    words: &'static [&'static str],
    /// The member of the contract that holds the declaration.
    member: &'run str,
    id: &'run str,
    code_name: Option<&'run Name>,
}

impl<'run> NamedHook<'run> {
    const fn new(words: &'static [&'static str], member: &'run str, id: &'run str) -> Self {
        Self {
            words,
            member,
            id,
            code_name: None,
        }
    }

    /// Two hooks of one method are refused with their requests, named after it.
    fn names(
        &self,
        options: &IdentifierOptions,
        server: &mut NameScope,
        refusals: &mut Refusals,
    ) -> Result<Option<HookMethodNames>, TargetFailure> {
        let at = IrLocation::root().below(&[self.member, self.id]);
        let own_segments = match self.code_name {
            Some(code_name) => code_name.segments.clone(),
            None => split_wire_name(self.id)?,
        };
        let mut segments = Vec::new();

        // Without a word of its own, the declaration is refused rather than named after `words`.
        if !own_segments.is_empty() {
            segments.extend(self.words.iter().map(|word| (*word).to_owned()));
            segments.extend(own_segments);
        }

        let role = Role::Operation;
        let written = wire_identifier(options, HOOK_KIND, self.id, segments, role, &at, refusals)?;

        Ok(written.map(|method| {
            let request = format!("{method}{REQUEST_SUFFIX}");

            server.take(HOOK_KIND, &request, at, refusals);

            HookMethodNames { method, request }
        }))
    }
}
