//! The `nextjs` target: the `next` module of each api, a route handler for its catch-all
//! `route.ts`, over the Next.js placement and the Web-standard modules of the Node server runtime.

mod entry_refusals;
mod next_module;
pub mod refusal_code;
mod target;

pub use next_module::{NEXT_IMPORT_SPECIFIERS, NEXT_MODULE};
pub use target::{NEXTJS, NEXTJS_FRAMEWORK};
