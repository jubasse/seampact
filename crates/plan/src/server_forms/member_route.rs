//! The member route of a resource beside an operation (`php/codegen/runtime/MemberRoute.php`,
//! which the generator calls to refuse a format that writes a member URL where none is found).

/// One operation of the contract, as the member route search reads it.
#[derive(Debug, Clone, Copy)]
pub(super) struct RouteCandidate<'contract> {
    /// The resource type of the operation, if it has a resource.
    pub resource_type: Option<&'contract str>,
    /// The name of the resource's id parameter, if it has one.
    pub id_param: Option<&'contract str>,
    /// The operation's path.
    pub path: &'contract str,
}

/// The member route found beside an operation: the path through the id placeholder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MemberRoute {
    /// The path up to and including the id placeholder.
    pub path: String,
    /// The name of the id parameter.
    pub id_param: String,
}

/// The first route of resource `resource_type` through its id placeholder whose parent path
/// `own_path` is, or starts with followed by `/`.
pub(super) fn find_member_route<'contract>(
    resource_type: Option<&str>,
    own_path: &str,
    routes: impl IntoIterator<Item = RouteCandidate<'contract>>,
) -> Option<MemberRoute> {
    let resource_type = resource_type?;

    routes
        .into_iter()
        .filter(|route| route.resource_type == Some(resource_type))
        .find_map(|route| member_route_below(own_path, route))
}

fn member_route_below(own_path: &str, route: RouteCandidate<'_>) -> Option<MemberRoute> {
    let id_param = route.id_param?;
    let placeholder = format!("{{{id_param}}}");
    let placeholder_start = route.path.find(&placeholder)?;
    let member_path = route.path.get(..placeholder_start + placeholder.len())?;
    // A path that begins with the placeholder has no parent path; the compiler never writes one.
    let parent_path = member_path.get(..placeholder_start.checked_sub(1)?)?;

    let is_beside = own_path == parent_path
        || own_path
            .strip_prefix(parent_path)
            .is_some_and(|rest| rest.starts_with('/'));

    is_beside.then(|| MemberRoute {
        path: member_path.to_owned(),
        id_param: id_param.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route<'contract>(
        resource_type: &'contract str,
        id_param: &'contract str,
        path: &'contract str,
    ) -> RouteCandidate<'contract> {
        RouteCandidate {
            resource_type: Some(resource_type),
            id_param: Some(id_param),
            path,
        }
    }

    #[test]
    fn a_route_of_the_resource_through_its_id_is_the_member_route_of_a_path_under_its_parent() {
        let routes = [
            route("Task", "taskId", "/v1/channels/{channelId}/tasks"),
            route("Task", "taskId", "/v1/channels/{channelId}/tasks/{taskId}"),
        ];

        let found = find_member_route(Some("Task"), "/v1/channels/{channelId}/tasks", routes);

        assert_eq!(
            found,
            Some(MemberRoute {
                path: "/v1/channels/{channelId}/tasks/{taskId}".to_owned(),
                id_param: "taskId".to_owned(),
            })
        );
    }

    #[test]
    fn a_path_below_the_parent_path_counts_and_a_sibling_prefix_does_not() {
        let routes = [route("Task", "taskId", "/v1/tasks/{taskId}")];

        assert!(find_member_route(Some("Task"), "/v1/tasks/search", routes).is_some());
        assert!(find_member_route(Some("Task"), "/v1/tasks", routes).is_some());
        assert!(find_member_route(Some("Task"), "/v1/tasksearch", routes).is_none());
        assert!(find_member_route(Some("Task"), "/v1/me/tasks", routes).is_none());
    }

    #[test]
    fn a_route_of_another_resource_or_with_another_id_name_is_not_a_member_route() {
        let routes = [
            route("Channel", "taskId", "/v1/tasks/{taskId}"),
            route("Task", "id", "/v1/tasks/{taskId}"),
            RouteCandidate {
                resource_type: Some("Task"),
                id_param: None,
                path: "/v1/tasks/{taskId}",
            },
        ];

        assert!(find_member_route(Some("Task"), "/v1/tasks", routes).is_none());
    }

    #[test]
    fn no_resource_type_has_no_member_route() {
        let routes = [route("Task", "taskId", "/v1/tasks/{taskId}")];

        assert!(find_member_route(None, "/v1/tasks", routes).is_none());
    }
}
