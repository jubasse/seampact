//! The `adonis` target: the `adonis` module of each api, the boundary built from its route table
//! over the `AdonisJS` placement of the Node server runtime, and its own `VineJS` validators.

mod adonis_module;
mod adonis_refusals;
mod target;
mod vinejs;

pub use target::{ADONIS, ADONIS_FRAMEWORK};
