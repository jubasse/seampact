//! The `ts` target: the TypeScript types of an api, one schemas module, three operation modules
//! (requests, answers, errors), the `Status` and `ErrorCode` constants and an index, and the
//! `types` descriptor the other targets link to.

mod api_constants;
mod generate;
mod http_reason_phrases;
mod layout;
mod module_context;
mod operation_errors;
mod operation_input;
mod operation_output;
pub mod refusal_code;
mod schemas_module;
mod sort_param;
mod target;
mod type_expression;

pub use target::{TYPES_ARTEFACT, TypesTarget};

/// The `ts` target, the instance the registry holds.
pub static TS: TypesTarget = TypesTarget;
