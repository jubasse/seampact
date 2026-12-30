//! The Rust names of the hooks of an api: a method per identity, right, rule and scope its operations use.

use indexmap::{IndexMap, IndexSet};
use seampact_code_model::{
    RequirementMember, api_unauthenticated_codes, identity_of, requirement_declarations,
    split_wire_name,
};
use seampact_ir::{ContractIr, ErrorCode, Identity, Name};
use seampact_naming::Role;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use super::{Scope, with_words};

/// The names of the `hooks` module of an api.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HookNames {
    /// The trait; none when its name was refused.
    pub hooks_trait: Option<String>,
    /// The hook that authenticates each identity, by identity id.
    pub identities: IndexMap<String, HookMethodNames>,
    /// The hook that decides each right, by right id.
    pub rights: IndexMap<String, HookMethodNames>,
    /// The hook that decides each rule, by rule id.
    pub rules: IndexMap<String, HookMethodNames>,
    /// The hook that resolves each scope, by scope id.
    pub scopes: IndexMap<String, HookMethodNames>,
    /// The names of the app's value of each scope, by scope id.
    pub scope_values: IndexMap<String, ScopeValueNames>,
}

/// The names of one hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookMethodNames {
    /// The method of the trait.
    pub method: String,
    /// The type of what it is asked.
    pub request: String,
    /// The enum of its denials.
    pub denial: String,
    /// The variant of each denial code, by code.
    pub denial_variants: IndexMap<String, String>,
}

impl HookMethodNames {
    /// The function of an operation's input type that reads alone the proof this hook of a rule is asked with.
    #[must_use]
    pub fn proof_reader(&self) -> String {
        format!("read_proof_to_{}", self.method)
    }
}

/// The names of the app's value of a scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeValueNames {
    /// The associated type of the trait, and the type parameter of what holds the value.
    pub type_name: String,
    /// The field that holds the value.
    pub field: String,
}

/// The words before the id of a declaration in the names of its hook.
struct HookWords {
    request: &'static [&'static str],
    denial: &'static [&'static str],
}

const IDENTITY_WORDS: HookWords = HookWords {
    request: &["authenticate"],
    denial: &[],
};
const RIGHT_WORDS: HookWords = HookWords {
    request: &["decide", "right"],
    denial: &["right"],
};
const RULE_WORDS: HookWords = HookWords {
    request: &["decide", "rule"],
    denial: &["rule"],
};
const SCOPE_WORDS: HookWords = HookWords {
    request: &["resolve"],
    denial: &["scope"],
};

/// The names of the module, whose types and methods are each one scope.
struct HookScopes<'run> {
    types: Scope,
    methods: Scope,
    refusals: &'run mut Refusals,
}

pub(super) fn hook_names(
    ir: &ContractIr,
    refusals: &mut Refusals,
) -> Result<HookNames, TargetFailure> {
    let mut scopes = HookScopes {
        types: Scope::new("hook"),
        methods: Scope::new("hook"),
        refusals,
    };
    let mut names = HookNames {
        hooks_trait: scopes.types.type_name(
            &with_words(&ir.api.name.segments, &["hooks"]),
            Role::Schema,
            IrLocation::root().below(&["api", "name"]),
            scopes.refusals,
        ),
        ..HookNames::default()
    };

    for (id, identity) in &ir.identities {
        let is_used = ir
            .operations
            .iter()
            .any(|operation| identity_of(operation) == Some(id));

        if is_used {
            let codes = identity_codes(ir, identity);

            scopes.add(
                &mut names.identities,
                "identities",
                id.as_str(),
                None,
                &IDENTITY_WORDS,
                &codes,
            )?;
        }
    }

    for asked in requirement_declarations(ir) {
        let (hooks, words, code_name) = match asked.member {
            RequirementMember::Rights => {
                let right = ir.rights.get(asked.name.as_str());
                let code_name = right.and_then(|right| right.code_name.as_ref());

                (&mut names.rights, &RIGHT_WORDS, code_name)
            }
            // Only a right has a code name.
            RequirementMember::Rules => (&mut names.rules, &RULE_WORDS, None),
        };

        scopes.add(
            hooks,
            asked.member.as_str(),
            &asked.name,
            code_name,
            words,
            &asked.codes,
        )?;
    }

    let used_scopes: IndexSet<&str> = ir
        .operations
        .iter()
        .flat_map(|operation| &operation.scopes)
        .map(|scope| scope.scope.as_str())
        .collect();
    let mut value_types = Scope::new("scope");

    for (id, scope) in &ir.scopes {
        if !used_scopes.contains(id.as_str()) {
            continue;
        }

        scopes.add(
            &mut names.scopes,
            "scopes",
            id.as_str(),
            None,
            &SCOPE_WORDS,
            &texts(&scope.errors),
        )?;

        let at = IrLocation::root().below(&["scopes", id.as_str()]);
        let segments = with_words(&split_wire_name(id.as_str())?, &["scope"]);
        let type_name = value_types.type_name(&segments, Role::Schema, at.clone(), scopes.refusals);
        let field = Scope::new("scope").member_name(
            id.as_str(),
            segments,
            Role::Member,
            at,
            scopes.refusals,
        )?;

        if let (Some(type_name), Some(field)) = (type_name, field) {
            let value = ScopeValueNames { type_name, field };

            names.scope_values.insert(id.to_string(), value);
        }
    }

    Ok(names)
}

/// The codes an authenticate hook denies with: those of the identity, or else the api's own, asked by an
/// operation of the identity or not, so that adding an operation renames nothing.
fn identity_codes(ir: &ContractIr, identity: &Identity) -> Vec<String> {
    let declared = match identity {
        Identity::Credential(credential) => texts(&credential.errors),
        Identity::Signed(signed) => texts(&signed.errors),
        Identity::Unknown(_) => Vec::new(),
    };

    if declared.is_empty() {
        return api_unauthenticated_codes(ir);
    }

    declared
}

fn texts(codes: &[ErrorCode]) -> Vec<String> {
    codes.iter().map(|code| code.as_str().to_owned()).collect()
}

impl HookScopes<'_> {
    fn add(
        &mut self,
        hooks: &mut IndexMap<String, HookMethodNames>,
        member: &str,
        id: &str,
        code_name: Option<&Name>,
        words: &HookWords,
        codes: &[String],
    ) -> Result<(), TargetFailure> {
        let at = IrLocation::root().below(&[member, id]);
        let id_segments = match code_name {
            Some(code_name) => code_name.segments.clone(),
            None => split_wire_name(id)?,
        };
        let request_segments = with_words(&owned(words.request), &borrowed(&id_segments));
        let denial_segments = with_words(
            &with_words(&owned(words.denial), &borrowed(&id_segments)),
            &["denial"],
        );
        let method = self.methods.member_name(
            id,
            request_segments.clone(),
            Role::Member,
            at.clone(),
            self.refusals,
        )?;
        let request =
            self.types
                .type_name(&request_segments, Role::Schema, at.clone(), self.refusals);
        let denial =
            self.types
                .type_name(&denial_segments, Role::Schema, at.clone(), self.refusals);
        let mut variants = Scope::new("error code");
        let mut denial_variants = IndexMap::new();

        for code in codes {
            let segments = split_wire_name(code)?;
            let place = at.below(&["errors"]);

            if let Some(variant) =
                variants.member_name(code, segments, Role::EnumMember, place, self.refusals)?
            {
                denial_variants.insert(code.clone(), variant);
            }
        }

        if let (Some(method), Some(request), Some(denial)) = (method, request, denial) {
            let names = HookMethodNames {
                method,
                request,
                denial,
                denial_variants,
            };

            hooks.insert(id.to_owned(), names);
        }

        Ok(())
    }
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn borrowed(segments: &[String]) -> Vec<&str> {
    segments.iter().map(String::as_str).collect()
}
