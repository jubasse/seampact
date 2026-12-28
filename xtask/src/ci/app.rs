//! `ci app <name>`: one sample app built with the binary of the change, by the scripts a developer
//! runs.

mod app_run;
mod command;
mod drf;
mod fastapi;
mod http_suite_app;
mod laravel;
mod packed_consumer;
mod spring;
mod work_directory;

pub use command::{app_request, run_app};
