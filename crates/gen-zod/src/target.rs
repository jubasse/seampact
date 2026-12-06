//! The `zod` target as the registry holds it: its row of the validators library.

use seampact_family_validators::{
    LibraryModuleSource, ValidatorsGeneration, ValidatorsLibrary, ValidatorsRendering,
    plan_validators_layout,
};
use seampact_plan::validators::plan_validators;
use seampact_target::{ImportSpecifierStyle, LinkKind};

use crate::layout::{ZOD_IMPORT, ZOD_VALIDATOR_STYLE};
use crate::operation_input::operation_input_module_source;
use crate::schema_module::schema_module_source;

/// The kinds the target provides: the `validators` link, in the `standard-schema` style.
const PROVIDED: &[(LinkKind, seampact_target::LinkStyle)] =
    &[(LinkKind::Validators, ZOD_VALIDATOR_STYLE)];

/// The `zod` row of the validators library.
pub(crate) const ZOD_LIBRARY: ValidatorsLibrary = ValidatorsLibrary {
    id: "zod",
    style: ZOD_VALIDATOR_STYLE,
    provided: PROVIDED,
    plan_layout: plan_validators_layout,
    generation: ValidatorsGeneration::Shared(ValidatorsRendering {
        plan: plan_validators,
        schema_module_source,
        operation_input_module_source,
        library_imports: zod_imports,
        support: None,
    }),
};

fn zod_imports(
    _module: &str,
    _source: &LibraryModuleSource,
    _style: ImportSpecifierStyle,
) -> String {
    ZOD_IMPORT.to_owned()
}
