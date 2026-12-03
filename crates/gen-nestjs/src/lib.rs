//! The `nestjs` target: the `nestjs` module of each api, the boundary built from its route table
//! over the `NestJS` placement of the Node server runtime, the composite decorator of each
//! operation, and the docs module for `@nestjs/swagger`.

mod nestjs_docs_module;
mod nestjs_module;
mod nestjs_options;
pub mod refusal_code;
mod target;

pub use nestjs_options::{DEFAULT_REPLY_MODE, NestjsOptions, ReplyMode, parse_nestjs_options};
pub use target::{NESTJS, NESTJS_HANDLER_FRAMEWORK, NESTJS_INTERCEPTOR_FRAMEWORK, NestjsTarget};
