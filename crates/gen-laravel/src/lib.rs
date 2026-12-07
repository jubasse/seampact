//! The `laravel` target: per api, the value types, the controller interfaces, the results and
//! exceptions replying through the boundary, the `FormRequest`s with their rules, the route
//! table (and `routes.php` under `routes: file`), the route names and URL builders, the
//! contract class, the identity hooks, the middleware, the service provider and the
//! unexpected-error listener interface.
//!
//! `convention` holds what Laravel decides as plain data (the route plan, the rule plan, the
//! class roles, the options, the releases); `php` prints it through the code model.

mod convention;
mod generate;
mod php;
mod target;

pub use target::{LARAVEL, LARAVEL_FRAMEWORK};
