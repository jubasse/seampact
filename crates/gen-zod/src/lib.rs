//! The `zod` target: Standard Schema validators per schema and direction, with object schemas left
//! unrefined so an app can extend them, one input validator per operation, and the `validators`
//! descriptor the other targets link to.

mod generate;
mod layout;
mod operation_input;
mod schema_module;
mod target;
mod validator_expression;

use seampact_family_validators::ValidatorsTarget;

use target::ZOD_LIBRARY;

/// The `zod` target, the instance the registry holds.
pub static ZOD: ValidatorsTarget = ValidatorsTarget::new(ZOD_LIBRARY);
