//! Everything the laravel target prints, through the code model and the PHP family library: the
//! `FormRequest`s, the route table, the boundary classes, the endpoints interfaces, the reply
//! decoration of the shared declarations and the routes and config scripts.

mod boundary;
mod endpoints;
mod form_request;
mod json_api_resource;
mod names;
mod replies;
mod route_files;
mod route_table;
mod rule_expressions;

pub(crate) use boundary::{BoundaryInput, boundary_declarations};
pub(crate) use endpoints::endpoints_declarations;
pub(crate) use form_request::{FormRequestInput, form_request_declaration};
pub(crate) use json_api_resource::{accept_resources, json_api_resource_declaration};
pub(crate) use names::LaravelNames;
pub(crate) use replies::decorate_replies;
pub(crate) use route_files::{CONFIG_FILE, ROUTES_FILE, config_script, routes_script};
pub(crate) use route_table::route_table_declaration;
