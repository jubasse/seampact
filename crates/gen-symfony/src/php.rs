//! Everything the symfony target prints, through the code model and the PHP family library: the
//! endpoints interfaces, the input constraints, the schema attributes, the route loader, the
//! input resolver, the bundle and the classes it registers.

mod access_table;
mod boundary_subscriber;
mod bundle;
mod controller_pass;
mod endpoints;
mod identity_files;
mod input_constraint;
mod input_resolver;
mod names;
mod route_loader;
mod schema_constraints;
mod settings;
mod syntax;

pub(crate) use access_table::access_table_declaration;
pub(crate) use boundary_subscriber::boundary_subscriber_declaration;
pub(crate) use bundle::{BundleInput, bundle_declaration};
pub(crate) use controller_pass::controller_pass_declaration;
pub(crate) use endpoints::endpoints_declarations;
pub(crate) use identity_files::api_identity_declarations;
pub(crate) use input_constraint::{InputConstraintInput, input_constraint_declarations};
pub(crate) use input_resolver::input_resolver_declaration;
pub(crate) use names::placed_operations;
pub use names::{InputRulesSupport, PlacedOperation, SymfonyNames};
pub(crate) use route_loader::{LoaderDefaults, route_loader_declaration};
pub(crate) use schema_constraints::add_schema_constraints;
pub(crate) use settings::settings_declaration;
pub use syntax::{
    chained, class_name_of, exclude_attribute, inline, protected_returning, service_set,
    string_type,
};
