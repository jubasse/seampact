//! The artefact switches of the spring-boot target (`SpringBootEntry.kt`, `checkArtefact`): the
//! boot check and the hooks access come with the target, and what it does not generate yet is
//! refused by name.
//!
//! `nativeDocs` is not declared: the springdoc annotations are not generated yet, so the app
//! config refuses the artefact before the target runs.

use seampact_plan::server_forms::{ARTEFACT_SWITCH_FIX, Delivery, Refusals};
use seampact_target::{ArtefactDeclaration, ArtefactId, ArtefactSet, HookBootCheck, IrLocation};

/// The `bootCheck` artefact.
pub const BOOT_CHECK_ARTEFACT: ArtefactId = ArtefactId::new("bootCheck");

/// The `accessHooks` artefact.
pub const ACCESS_HOOKS_ARTEFACT: ArtefactId = ArtefactId::new("accessHooks");

/// The artefacts of the target: the boot check and the hooks access, both on by default.
pub const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::on(ACCESS_HOOKS_ARTEFACT),
];

const ARTEFACTS_KEY: &str = "artefacts";
const HOOKS_KEY: &str = "hooks";

/// Refuses each switch the entry wrote that the target waits to generate: native access
/// (`accessHooks: false`) and `bootCheck.hooks: warn`.
pub fn refuse_waiting_switches(
    artefacts: &ArtefactSet,
    hook_check: HookBootCheck,
    refusals: &mut Refusals,
) {
    if !artefacts.is_on(ACCESS_HOOKS_ARTEFACT) {
        refusals.waiting_with_fix(
            "artefacts.accessHooks",
            "The artefact switch 'accessHooks: false' (native access)",
            &IrLocation::root().below(&[ARTEFACTS_KEY, ACCESS_HOOKS_ARTEFACT.as_str()]),
            Delivery::Consumer,
            ARTEFACT_SWITCH_FIX,
        );
    }

    if artefacts.is_on(BOOT_CHECK_ARTEFACT) && hook_check == HookBootCheck::Warn {
        refusals.waiting_with_fix(
            "artefacts.bootCheck.hooks.warn",
            "'bootCheck.hooks: warn' (start with hooks missing)",
            &IrLocation::root().below(&[ARTEFACTS_KEY, BOOT_CHECK_ARTEFACT.as_str(), HOOKS_KEY]),
            Delivery::Consumer,
            ARTEFACT_SWITCH_FIX,
        );
    }
}
