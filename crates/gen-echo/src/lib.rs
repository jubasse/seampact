//! The `echo` target: per api one Go package of the app, whose files `seampact-family-go` writes but for `api.go`,
//! which this crate does.

mod api_module;
mod generate;
mod path_refusals;
mod target;

pub use target::{ECHO, EchoServer};
