//! What a Go server entry asks: its options and artefact switches, each refusal collected.

use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_naming::IdentifierOptions;
use seampact_plan::refusal_code::{
    OPTIONS_BODY_VALIDATION_UNSUPPORTED, OPTIONS_CATCH_ALL_UNSUPPORTED,
    OPTIONS_RESPONSES_UNSUPPORTED,
};
use seampact_plan::server_forms::{
    NATIVE_ACCESS_DESCRIPTION, Refusals, refuse_boot_check_off, refuse_native_access,
};
use seampact_target::{
    ArtefactSet, BOOT_CHECK_ARTEFACT, HookBootCheck, IrLocation, TargetId,
    refusal_code as target_refusal_code,
};

use crate::naming_options::{ESCAPE_OPTION, SUFFIXES_OPTION, identifier_options};
use crate::package_place::PACKAGE_OPTION;
use crate::refusal_code::{ARTEFACTS_BOOT_CHECK_HOOKS_UNSUPPORTED, OPTIONS_HOOKS_UNSUPPORTED};

const CATCH_ALL_KEY: &str = "catchAll";
const HOOKS_KEY: &str = "hooks";
const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";

/// The parts of a target entry a Go server target reads beside its mount and its route check.
#[derive(Debug, Clone, Copy)]
pub struct GoEntry<'run> {
    /// The entry's `options`.
    pub options: &'run JsonObject,
    /// The switched-on artefacts.
    pub artefacts: &'run ArtefactSet,
    /// The hook boot check level.
    pub hook_check: HookBootCheck,
}

/// Reads the entry of the `target` target and how it renames identifiers; every refusal goes to
/// `refusals`.
///
/// `wrappers` names, as Go writes them, what the app installs where another server has `catchAll`.
pub fn read_entry_settings(
    target: TargetId,
    entry: &GoEntry<'_>,
    wrappers: &str,
    refusals: &mut Refusals,
) -> IdentifierOptions {
    for (key, value) in entry.options {
        refuse_option(target, key, value, wrappers, refusals);
    }

    refuse_artefact_switches(target, entry, refusals);

    identifier_options(entry.options, refusals)
}

fn refuse_option(
    target: TargetId,
    key: &str,
    value: &JsonValue,
    wrappers: &str,
    refusals: &mut Refusals,
) {
    let removal = || format!("Remove '{key}' from the target's `options`.");
    let (code, message, fix) = match key {
        PACKAGE_OPTION | SUFFIXES_OPTION | ESCAPE_OPTION => return,
        CATCH_ALL_KEY => (
            OPTIONS_CATCH_ALL_UNSUPPORTED,
            format!(
                "The option 'catchAll' is set, but the {target} target has no such option: what the app installs of {wrappers} takes its place."
            ),
            format!("Remove 'catchAll', and install {wrappers} or leave it out."),
        ),
        HOOKS_KEY => (
            OPTIONS_HOOKS_UNSUPPORTED,
            format!(
                "The option 'hooks' is {}, but the {target} target vendors no type of the core.",
                stringify_json(value)
            ),
            "Remove 'hooks': the package imports the published core.".to_owned(),
        ),
        RESPONSES_KEY => (
            OPTIONS_RESPONSES_UNSUPPORTED,
            format!(
                "The option 'responses' has no subject: the {target} target installs no check of the replies."
            ),
            removal(),
        ),
        BODY_VALIDATION_KEY => (
            OPTIONS_BODY_VALIDATION_UNSUPPORTED,
            format!(
                "The option 'bodyValidation' has no subject: the {target} target installs no check of the replies."
            ),
            removal(),
        ),
        _ => (
            target_refusal_code::OPTIONS_UNKNOWN,
            format!(
                "The option '{key}' is not one the {target} target knows; it takes '{PACKAGE_OPTION}', '{SUFFIXES_OPTION}' and '{ESCAPE_OPTION}'."
            ),
            removal(),
        ),
    };

    refusals.add(code, message, &fix, &IrLocation::root().below(&[key]));
}

fn refuse_artefact_switches(target: TargetId, entry: &GoEntry<'_>, refusals: &mut Refusals) {
    refuse_native_access(entry.artefacts, NATIVE_ACCESS_DESCRIPTION, refusals);

    if !entry.artefacts.is_on(BOOT_CHECK_ARTEFACT) {
        refuse_boot_check_off(refusals);

        return;
    }

    let level = match entry.hook_check {
        HookBootCheck::Error => return,
        HookBootCheck::Warn => "warn",
        HookBootCheck::Off => "off",
    };

    refusals.add(
        ARTEFACTS_BOOT_CHECK_HOOKS_UNSUPPORTED,
        format!(
            "The entry sets 'artefacts.bootCheck.hooks' to '{level}', but the {target} target has no boot check of the hooks."
        ),
        "Remove 'artefacts.bootCheck.hooks': a missing hook does not compile.",
        &IrLocation::root().below(&["artefacts", BOOT_CHECK_ARTEFACT.as_str(), HOOKS_KEY]),
    );
}
