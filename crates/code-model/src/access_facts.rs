//! What a hook of an api is told about a caller, in no language: who is there on each operation
//! that asks, and how each right is asked.

mod held_members;
mod presence;
mod right_asks;

pub use held_members::EACH_VALUE;
pub use presence::{
    AccessPresence, PrincipalFacts, principal_facts, refuse_several_principals, scope_ids,
    scope_presences,
};
pub use right_asks::{
    RightAsk, refuse_other_scopes, refuse_scope_sources, right_asks, subject_presence,
};
