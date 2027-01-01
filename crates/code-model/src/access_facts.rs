//! What a hook of an api is told about a caller, in no language: who is there on each operation
//! that asks, how each right is asked, and which members of a reply ask one.

mod held_members;
mod open_variant;
mod output_rights;
mod presence;
mod restricted_items;
mod right_asks;

pub use open_variant::refuse_open_variant;
pub use output_rights::{
    AskedCallers, asked_callers, output_rights, refuse_unheld_rights, rights_of_response,
    root_schema,
};
pub use presence::{
    AccessPresence, PrincipalFacts, principal_facts, refuse_several_principals, scope_ids,
    scope_presences,
};
pub use restricted_items::refuse_restricted_items;
pub use right_asks::{
    RightAsk, asked_caller_presence, refuse_other_scopes, refuse_scope_sources, right_asks,
    subject_presence,
};
