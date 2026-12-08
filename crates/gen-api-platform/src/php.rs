//! Everything the api-platform target prints, through the code model and the PHP family library:
//! the resource of each endpoints interface, the processor of each operation, the reply
//! decorator and the services the bundle registers for them.

mod bundle_services;
mod placement;
mod processor;
mod reply_decorator;
mod resource;
mod runtime;

pub(crate) use bundle_services::bundle_services;
pub(crate) use placement::{ApiPlatformPlacement, claim_placement};
pub(crate) use processor::processor_declarations;
pub(crate) use reply_decorator::reply_decorator_declaration;
pub(crate) use resource::resource_declarations;
pub(crate) use runtime::runtime_class;
