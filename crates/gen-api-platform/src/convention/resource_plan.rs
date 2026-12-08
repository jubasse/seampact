//! The operations of one resource as the resource writes them (`ResourceFile.php`): each with its
//! API Platform operation class, its route name and path, and a link per path placeholder.

use seampact_diagnostics::InternalError;
use seampact_gen_symfony::LoaderRoute;
use seampact_ir::Operation;
use seampact_plan::server_forms::{placeholder_wire_name, route_name};
use seampact_target::TargetFailure;

use crate::convention::operation_class;

const PATH_SEPARATOR: char = '/';

/// One operation of a resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResourceOperation {
    /// The contract operation's id.
    pub operation_id: String,
    /// The API Platform operation class of its method.
    pub operation_class: &'static str,
    /// The route's name.
    pub route_name: String,
    /// The Symfony path, mount included.
    pub path: String,
    /// The path placeholders' names, in path order.
    pub placeholders: Vec<String>,
}

/// The operations of one resource, in the order given; an operation with no route in `routes`
/// (its path was refused) is left out.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation whose method API Platform has no class for.
pub(crate) fn plan_resource_operations(
    api_id: &str,
    operations: &[&Operation],
    routes: &[LoaderRoute],
) -> Result<Vec<ResourceOperation>, TargetFailure> {
    let mut planned = Vec::with_capacity(operations.len());

    for operation in operations {
        let Some(route) = routes
            .iter()
            .find(|route| route.operation_id == operation.id.as_str())
        else {
            continue;
        };
        let method = operation.method.as_str();
        let class_name = operation_class(method).ok_or_else(|| {
            InternalError::new(format!(
                "The operation '{}' has the method '{method}', which API Platform has no operation class for.",
                operation.id
            ))
        })?;

        planned.push(ResourceOperation {
            operation_id: operation.id.to_string(),
            operation_class: class_name,
            route_name: route_name(api_id, operation.id.as_str()),
            path: route.path.clone(),
            placeholders: placeholders_of(&route.path),
        });
    }

    Ok(planned)
}

fn placeholders_of(path: &str) -> Vec<String> {
    path.split(PATH_SEPARATOR)
        .filter_map(placeholder_wire_name)
        .map(str::to_owned)
        .collect()
}
