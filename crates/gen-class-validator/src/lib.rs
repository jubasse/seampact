//! The `class-validator` target: decorated DTO classes per schema and direction, a Standard
//! Schema adapter over each, one request DTO and adapter per operation, its copied runtime, and
//! the `validators` descriptor the other targets link to.

mod dto_field;
mod dto_module;
mod dto_refusals;
mod generate;
mod layout;
mod library_imports;
mod operation_input;
mod runtime_files;
mod schema_module;
mod target;

pub use target::{ClassValidatorTarget, VALIDATORS_ARTEFACT};

/// The `class-validator` target, the instance the registry holds.
pub static CLASS_VALIDATOR: ClassValidatorTarget = ClassValidatorTarget;
