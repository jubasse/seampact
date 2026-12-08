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
mod generate;
mod php;
mod target;

pub use target::{SYMFONY, SYMFONY_FRAMEWORK};
