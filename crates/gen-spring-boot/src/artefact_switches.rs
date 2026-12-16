//! The artefact switches of the spring-boot target (`SpringBootEntry.kt`, `checkArtefact`): the
//! boot check and the hooks access come with the target, and what it does not generate yet is
//! refused by name.
//! `nativeDocs` is declared off: the entry switches the springdoc annotations on.

use seampact_plan::server_forms::{Refusals, refuse_hooks_warn, refuse_native_access};
use seampact_target::{
    ACCESS_HOOKS_ARTEFACT, ArtefactDeclaration, ArtefactSet, BOOT_CHECK_ARTEFACT, HookBootCheck,
    NATIVE_DOCS_ARTEFACT,
};

const NATIVE_ACCESS_DESCRIPTION: &str = "The artefact switch 'accessHooks: false' (native access)";

/// The artefacts of the target: the boot check and the hooks access, on by default, and the
/// springdoc annotations, off.
pub const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::on(ACCESS_HOOKS_ARTEFACT),
    ArtefactDeclaration::off(NATIVE_DOCS_ARTEFACT),
];

/// Refuses each switch the entry wrote that the target waits to generate: native access
/// (`accessHooks: false`) and `bootCheck.hooks: warn`.
pub fn refuse_waiting_switches(
    artefacts: &ArtefactSet,
    hook_check: HookBootCheck,
    refusals: &mut Refusals,
) {
    refuse_native_access(artefacts, NATIVE_ACCESS_DESCRIPTION, refusals);

    if artefacts.is_on(BOOT_CHECK_ARTEFACT) && hook_check == HookBootCheck::Warn {
        refuse_hooks_warn(refusals);
    }
}
