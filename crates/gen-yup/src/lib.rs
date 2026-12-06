//! The `yup` target: yup validators per schema and direction, one Standard Schema input validator
//! per operation, the shared `yup-support` module, and the `validators` descriptor the other
//! targets link to.

mod generate;
mod layout;
mod module_rendering;
mod operation_input;
mod path_keys;
mod schema_module;
mod target;
mod validator_expression;
mod yup_support;

use seampact_family_validators::ValidatorsTarget;

use target::YUP_LIBRARY;

/// The `yup` target, the instance the registry holds.
pub static YUP: ValidatorsTarget = ValidatorsTarget::new(YUP_LIBRARY);
