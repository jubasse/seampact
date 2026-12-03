//! What a Next.js entry asks and the placement cannot serve: no framework-route boot check reads
//! the app's routes on Next.js, a catch-all route file at the app's root, and an unserved path
//! left to an app whose only route of the api is the catch-all.

use seampact_family_node_server::PlacementEntry;
use seampact_plan::mounted_base_paths;
use seampact_target::{FrameworkRouteCheck, Refusal, RouteCheckOrigin};

use crate::refusal_code;

const NO_BASE_PATH: &str = "";

/// The refusals of the entry, in the order the placement reads it.
pub fn next_entry_refusals(entry: &PlacementEntry<'_>) -> Vec<Refusal> {
    let mut refusals = framework_route_refusals(entry);

    refusals.extend(empty_base_path_refusals(entry));
    refusals.extend(catch_all_refusals(entry));

    refusals
}

fn framework_route_refusals(entry: &PlacementEntry<'_>) -> Vec<Refusal> {
    let FrameworkRouteCheck::On {
        allowed, origin, ..
    } = entry.framework_routes
    else {
        return Vec::new();
    };

    if !allowed.is_empty() {
        return vec![Refusal::new(
            refusal_code::FRAMEWORK_ROUTES_UNSUPPORTED,
            "The entry allow-lists 'frameworkRoutes', but no check reads a Next.js app's routes: Next.js gives a route handler no list of them.",
            "Remove 'frameworkRoutes' and keep the app's own route files and rewrites outside the api's base paths.",
        )];
    }

    if *origin != RouteCheckOrigin::Written {
        return Vec::new();
    }

    vec![Refusal::new(
        refusal_code::BOOT_CHECK_FRAMEWORK_ROUTES_UNSUPPORTED,
        "The entry sets 'artefacts.bootCheck.frameworkRoutes', but Next.js has no framework-route boot check: no check reads the app's routes.",
        "Set 'artefacts.bootCheck.frameworkRoutes' to false or remove it.",
    )]
}

fn empty_base_path_refusals(entry: &PlacementEntry<'_>) -> Vec<Refusal> {
    let base_paths = mounted_base_paths(entry.ir, entry.mount);

    if !base_paths.iter().any(|base_path| base_path == NO_BASE_PATH) {
        return Vec::new();
    }

    vec![Refusal::new(
        refusal_code::PATH_BASE_EMPTY_UNSUPPORTED,
        "The api is served under an empty base path, so its catch-all route file would sit at the app's root and take every page.",
        "Give the api a base path, through its surface prefix or the entry's 'mount'.",
    )]
}

fn catch_all_refusals(entry: &PlacementEntry<'_>) -> Vec<Refusal> {
    if entry.options.catch_all {
        return Vec::new();
    }

    vec![Refusal::new(
        refusal_code::OPTIONS_CATCH_ALL_UNSUPPORTED,
        "The entry sets 'catchAll: false', but on Next.js the api's catch-all route file is its only route: no app route could serve a path it leaves.",
        "Remove 'catchAll' or set it to true.",
    )]
}
