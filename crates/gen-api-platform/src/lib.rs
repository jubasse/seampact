//! The `api-platform` target: the Symfony target's whole tree for the api, with its boundary
//! reading the operation marker from the route, and beside it the API Platform resources, the
//! processors that hand each operation's input to the developer's handler and the decorator that
//! writes the contract reply, which the api's bundle registers.
//!
//! `convention` holds what API Platform decides as plain data; `php` prints it through the code
//! model.

mod convention;
mod php;
mod target;

pub use target::{API_PLATFORM, API_PLATFORM_FRAMEWORK};
