//! The TypeScript validators library every validators target shares.
//!
//! A validators target (zod, yup, class-validator) plans its export names in a layout, writes
//! each module from a [`ModuleSource`], adds the api's index file, and reads the `rules`
//! option, over the plan of `seampact_plan::validators`.

mod index_file;
mod layout;
mod module_source;
pub mod refusal_code;
mod rules_option;
mod shared_generation;
mod validators_library;
mod wire_checks;

pub use index_file::index_file;
pub use layout::{
    OPERATION_INPUT_MODULE, WIRE_CHECKS_MODULE, plan_validators_layout, schema_module,
    schema_namespace, validators_descriptor,
};
pub use module_source::{ModuleSource, NamespaceImport, module_contents};
pub use rules_option::{RULES_MODES, ValidatorsOptions, parse_validators_options};
pub use seampact_plan::target_options::RulesMode;
pub use shared_generation::{
    LibraryModuleSource, SupportModule, ValidatorsRendering, generate_shared_validators,
};
pub use validators_library::{
    VALIDATORS_ARTEFACT, ValidatorsGeneration, ValidatorsLibrary, ValidatorsTarget,
    validators_metadata,
};
pub use wire_checks::{
    CODE_POINT_LENGTH, IS_DATE_TIME, IS_INTEGER_MULTIPLE, UUID_LAYOUT, WIRE_CHECKS_SOURCE,
    WireCheck,
};
