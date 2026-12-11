//! The Django emitters every Django target shares: the boundary, settings and URL modules of an
//! api and the options its targets read.

mod boundary_module;
mod settings_module;
mod target_options;
mod urls_module;

pub use boundary_module::{
    BoundaryBase, BoundaryInput, DJANGO_BOUNDARY_BASE, ModelFramework, SETTINGS_MODULE,
    allowed_framework_routes, boundary_module,
};
pub use settings_module::{SettingsKey, settings_module};
pub use target_options::{
    ACCESS_HOOKS_ARTEFACT, BOOT_CHECK_ARTEFACT, BootCheck, DjangoOptionsInput, DjangoTargetOptions,
    OPTIONS_LAYOUT_UNSUPPORTED, OPTIONS_NAMING_UNSUPPORTED, ROUTE_HELPERS_ARTEFACT, RunTimeOption,
    django_target_options,
};
pub use urls_module::{
    ContractPath, PATH_ARGUMENT_PREFIX, contract_paths, routes_named_by_path, urls_module,
};
