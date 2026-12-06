//! Which app routes the framework-route boot check reads (`artefacts.bootCheck.frameworkRoutes`).

use seampact_target::{FrameworkRouteCheck, FrameworkRouteScope};

/// The scope of an entry's framework-route check: `strict` reads every app route, `contract`
/// (the default) those that can serve a path under one of the api's mounted base paths.
#[must_use]
pub fn framework_route_scope_of(check: &FrameworkRouteCheck) -> FrameworkRouteScope {
    match check {
        FrameworkRouteCheck::On {
            scope: FrameworkRouteScope::Strict,
            ..
        } => FrameworkRouteScope::Strict,
        FrameworkRouteCheck::On { .. } | FrameworkRouteCheck::Off => FrameworkRouteScope::Contract,
    }
}

#[cfg(test)]
mod tests {
    use seampact_target::RouteCheckOrigin;

    use super::*;

    #[test]
    fn only_a_strict_check_is_strict() {
        let strict = FrameworkRouteCheck::On {
            allowed: Vec::new(),
            scope: FrameworkRouteScope::Strict,
            origin: RouteCheckOrigin::Written,
        };

        assert_eq!(
            framework_route_scope_of(&strict),
            FrameworkRouteScope::Strict
        );
        assert_eq!(
            framework_route_scope_of(&FrameworkRouteCheck::DEFAULT),
            FrameworkRouteScope::Contract
        );
        assert_eq!(
            framework_route_scope_of(&FrameworkRouteCheck::Off),
            FrameworkRouteScope::Contract
        );
    }
}
