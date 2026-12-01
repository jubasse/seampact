//! The framework-route check as the route table writes it.

use seampact_target::{FrameworkRouteCheck, FrameworkRouteScope};

use crate::route_table_source::SourceValue;

/// The check's `allowed` list and scope, with the (mounted) base paths the overlapping app routes
/// are read against unless the scope is strict.
#[must_use]
pub fn framework_routes_value(check: &FrameworkRouteCheck, base_paths: &[String]) -> SourceValue {
    let FrameworkRouteCheck::On { allowed, scope, .. } = check else {
        return SourceValue::object([("status", SourceValue::text("off"))]);
    };

    let allowances = allowed.iter().map(|allowance| {
        let method = allowance
            .method
            .as_ref()
            .map(|method| ("method", SourceValue::text(method.to_uppercase())));
        let path = ("path", SourceValue::text(&allowance.path));
        let reason = ("reason", SourceValue::text(&allowance.reason));

        SourceValue::object(method.into_iter().chain([path, reason]))
    });
    let scope_value = match scope {
        FrameworkRouteScope::Strict => SourceValue::text("strict"),
        FrameworkRouteScope::Contract => SourceValue::object([(
            "basePaths",
            SourceValue::List(base_paths.iter().map(SourceValue::text).collect()),
        )]),
    };

    SourceValue::object([
        ("status", SourceValue::text("on")),
        ("allowed", SourceValue::List(allowances.collect())),
        ("scope", scope_value),
    ])
}
