//! What a Rust server entry asks: `catchAll`, `handlers` and the artefact switches, each refusal
//! collected and each refused value read as its default.

use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::refusal_code::{
    BOOT_CHECK_FRAMEWORK_ROUTES_UNSUPPORTED, FRAMEWORK_ROUTES_UNSUPPORTED,
    OPTIONS_HANDLERS_UNSUPPORTED, OPTIONS_NAMING_UNSUPPORTED,
};
use seampact_plan::server_forms::{
    Refusals, refuse_boot_check_off, refuse_hooks_off, refuse_hooks_warn, refuse_native_access,
};
use seampact_plan::target_options::read_flag_option;
use seampact_target::{
    ArtefactSet, AskedRouteCheck, BOOT_CHECK_ARTEFACT, FrameworkRouteCheck, HookBootCheck,
    IrLocation, TargetId, refusal_code as target_refusal_code,
};

use crate::refusal_code::{
    OPTIONS_BODY_VALIDATION_UNSUPPORTED, OPTIONS_FRAMEWORK_ETAG_UNSUPPORTED,
    OPTIONS_RESPONSES_UNSUPPORTED,
};

const CATCH_ALL_KEY: &str = "catchAll";
const HANDLERS_KEY: &str = "handlers";
const PER_RESOURCE: &str = "perResource";
const NAMING_KEYS: [&str; 3] = ["suffixes", "escape", "enumCase"];
const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";
const FRAMEWORK_ETAG_KEY: &str = "frameworkEtag";
const NATIVE_ACCESS_DESCRIPTION: &str = "'accessHooks: false' (native access)";

/// The parts of a target entry a Rust server target reads.
#[derive(Debug, Clone, Copy)]
pub struct RustEntry<'run> {
    /// The entry's `options`.
    pub options: &'run JsonObject,
    /// The switched-on artefacts.
    pub artefacts: &'run ArtefactSet,
    /// The hook boot check level.
    pub hook_check: HookBootCheck,
    /// The framework-route check the entry asks.
    pub framework_routes: &'run FrameworkRouteCheck,
}

/// Who answers a path under those of the api that no operation has, as `catchAll` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownPaths {
    /// `catchAll: true`, the default.
    AnsweredByApi,
    /// `catchAll: false`.
    LeftToApp,
}

/// Reads the entry of the `target` target; every refusal goes to `refusals`.
pub fn read_entry_settings(
    target: TargetId,
    entry: &RustEntry<'_>,
    refusals: &mut Refusals,
) -> UnknownPaths {
    for (key, value) in entry.options {
        refuse_option(target, key, value, refusals);
    }

    refuse_artefact_switches(entry, refusals);
    refuse_framework_routes(target, entry.framework_routes, refusals);

    read_unknown_paths(entry.options, refusals)
}

fn read_unknown_paths(options: &JsonObject, refusals: &mut Refusals) -> UnknownPaths {
    let mut found = Vec::new();
    let is_caught = read_flag_option(options, CATCH_ALL_KEY, true, stringify_json, &mut found);

    refusals.add_at_free_places(found);

    if is_caught {
        UnknownPaths::AnsweredByApi
    } else {
        UnknownPaths::LeftToApp
    }
}

fn refuse_option(target: TargetId, key: &str, value: &JsonValue, refusals: &mut Refusals) {
    let (code, message) = match key {
        CATCH_ALL_KEY => return,
        HANDLERS_KEY if value.as_text() == Some(PER_RESOURCE) => return,
        HANDLERS_KEY => {
            refusals.add(
                OPTIONS_HANDLERS_UNSUPPORTED,
                format!(
                    "The option 'handlers' is {}; the {target} target groups operations per resource only (ADR 0007 'perResource').",
                    stringify_json(value)
                ),
                "Set 'handlers' to 'perResource', or leave it out.",
                &IrLocation::root().below(&[key]),
            );

            return;
        }
        RESPONSES_KEY => (
            OPTIONS_RESPONSES_UNSUPPORTED,
            format!(
                "The option 'responses' has no subject: the {target} target writes every reply from a typed result."
            ),
        ),
        BODY_VALIDATION_KEY => (
            OPTIONS_BODY_VALIDATION_UNSUPPORTED,
            format!(
                "The option 'bodyValidation' has no subject: the {target} target writes every reply from a typed result."
            ),
        ),
        FRAMEWORK_ETAG_KEY => (
            OPTIONS_FRAMEWORK_ETAG_UNSUPPORTED,
            format!(
                "The option 'frameworkEtag' has no subject: the framework of the {target} target adds no ETag."
            ),
        ),
        _ if NAMING_KEYS.contains(&key) => (
            OPTIONS_NAMING_UNSUPPORTED,
            format!(
                "The naming option '{key}' is not taken by the {target} target: it names Rust with the defaults of ADR 0007."
            ),
        ),
        _ => (
            target_refusal_code::OPTIONS_UNKNOWN,
            format!(
                "The option '{key}' is not one the {target} target knows; it takes '{CATCH_ALL_KEY}' and '{HANDLERS_KEY}'."
            ),
        ),
    };

    refusals.add(
        code,
        message,
        &format!("Remove '{key}' from the target's `options`."),
        &IrLocation::root().below(&[key]),
    );
}

fn refuse_artefact_switches(entry: &RustEntry<'_>, refusals: &mut Refusals) {
    refuse_native_access(entry.artefacts, NATIVE_ACCESS_DESCRIPTION, refusals);

    if !entry.artefacts.is_on(BOOT_CHECK_ARTEFACT) {
        refuse_boot_check_off(refusals);

        return;
    }

    match entry.hook_check {
        HookBootCheck::Error => {}
        HookBootCheck::Warn => refuse_hooks_warn(refusals),
        HookBootCheck::Off => refuse_hooks_off(refusals),
    }
}

fn refuse_framework_routes(target: TargetId, check: &FrameworkRouteCheck, refusals: &mut Refusals) {
    match check.asked_by_entry() {
        None => {}
        Some(AskedRouteCheck::AllowList) => refusals.add(
            FRAMEWORK_ROUTES_UNSUPPORTED,
            format!(
                "The entry allow-lists 'frameworkRoutes', but the {target} target checks no route of the app."
            ),
            "Remove 'frameworkRoutes'.",
            &IrLocation::root().below(&["frameworkRoutes"]),
        ),
        Some(AskedRouteCheck::Switch) => refusals.add(
            BOOT_CHECK_FRAMEWORK_ROUTES_UNSUPPORTED,
            format!(
                "The entry sets 'artefacts.bootCheck.frameworkRoutes', but the {target} target has no framework-route boot check."
            ),
            "Set 'artefacts.bootCheck.frameworkRoutes' to false or remove it.",
            &IrLocation::root().below(&["artefacts", BOOT_CHECK_ARTEFACT.as_str(), "frameworkRoutes"]),
        ),
    }
}
