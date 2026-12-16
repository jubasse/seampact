//! The `symfony` target: per api, the value types, the controller interfaces, the results and
//! exceptions of the shared declarations, then the Symfony placement: the endpoints
//! interfaces, each operation's input constraint, the contract class, the identity hooks, the
//! route loader, the route names and URL builders, the input resolver, the bundle with its
//! configuration, passes and boundary subscriber, and the api's operation attribute and hook
//! interfaces.
//!
//! `convention` holds what Symfony decides as plain data; `php` prints it through the code
//! model.

mod convention;
mod flavour;
mod generate;
mod php;
mod target;

pub use convention::{ClassRole, LoaderRoute};
pub use flavour::{FlavourClaim, FlavourInput, GeneratedClass, InputRulesPolicy, SymfonyFlavour};
pub use generate::generate_with_flavour;
pub use php::{
    InputRulesSupport, PlacedOperation, SymfonyNames, chained, class_name_of, exclude_attribute,
    inline, protected_returning, service_set, string_type,
};
pub use target::{SYMFONY, SYMFONY_FRAMEWORK, SYMFONY_ROW};
