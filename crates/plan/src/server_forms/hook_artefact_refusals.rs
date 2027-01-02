//! The refusals of the boot check and hook artefact switches a native server target does not
//! generate yet: native access (`accessHooks: false`), `bootCheck: false` and the `bootCheck.hooks`
//! levels other than `error`.

use seampact_target::{ACCESS_HOOKS_ARTEFACT, ArtefactSet, BOOT_CHECK_ARTEFACT, IrLocation};

use crate::server_forms::{ARTEFACT_SWITCH_FIX, Delivery, Refusals};

const ARTEFACTS_KEY: &str = "artefacts";
const HOOKS_KEY: &str = "hooks";
const NATIVE_ACCESS_FORM: &str = "artefacts.accessHooks";
const HOOKS_WARN_FORM: &str = "artefacts.bootCheck.hooks.warn";
const HOOKS_WARN_DESCRIPTION: &str = "'bootCheck.hooks: warn' (start with hooks missing)";
const HOOKS_OFF_FORM: &str = "artefacts.bootCheck.hooks.off";
/// How a target with no wording of its own names the switch [`refuse_native_access`] refuses.
pub const NATIVE_ACCESS_DESCRIPTION: &str = "'accessHooks: false' (native access)";
const HOOKS_OFF_DESCRIPTION: &str = "'bootCheck.hooks: off' (start with hooks missing)";
const BOOT_CHECK_OFF_FORM: &str = "artefacts.bootCheck";
const BOOT_CHECK_OFF_DESCRIPTION: &str = "'bootCheck: false' (start with no check)";

/// Refuses native access, `accessHooks: false`, as a form that waits for a consumer; the target
/// words the switch in `description`.
pub fn refuse_native_access(artefacts: &ArtefactSet, description: &str, refusals: &mut Refusals) {
    if artefacts.is_on(ACCESS_HOOKS_ARTEFACT) {
        return;
    }

    refusals.waiting_with_fix(
        NATIVE_ACCESS_FORM,
        description,
        &IrLocation::root().below(&[ARTEFACTS_KEY, ACCESS_HOOKS_ARTEFACT.as_str()]),
        Delivery::Consumer,
        ARTEFACT_SWITCH_FIX,
    );
}

/// Refuses `bootCheck.hooks: warn` as a form that waits for a consumer.
pub fn refuse_hooks_warn(refusals: &mut Refusals) {
    refuse_hooks_level(HOOKS_WARN_FORM, HOOKS_WARN_DESCRIPTION, refusals);
}

/// Refuses `bootCheck.hooks: off` as a form that waits for a consumer.
pub fn refuse_hooks_off(refusals: &mut Refusals) {
    refuse_hooks_level(HOOKS_OFF_FORM, HOOKS_OFF_DESCRIPTION, refusals);
}

/// Refuses `bootCheck: false` as a form that waits for a consumer.
pub fn refuse_boot_check_off(refusals: &mut Refusals) {
    refusals.waiting_with_fix(
        BOOT_CHECK_OFF_FORM,
        BOOT_CHECK_OFF_DESCRIPTION,
        &IrLocation::root().below(&[ARTEFACTS_KEY, BOOT_CHECK_ARTEFACT.as_str()]),
        Delivery::Consumer,
        ARTEFACT_SWITCH_FIX,
    );
}

fn refuse_hooks_level(form: &str, description: &str, refusals: &mut Refusals) {
    refusals.waiting_with_fix(
        form,
        description,
        &IrLocation::root().below(&[ARTEFACTS_KEY, BOOT_CHECK_ARTEFACT.as_str(), HOOKS_KEY]),
        Delivery::Consumer,
        ARTEFACT_SWITCH_FIX,
    );
}

#[cfg(test)]
mod tests {
    use seampact_target::TargetId;

    use super::*;

    fn artefacts_with_hooks(on: bool) -> ArtefactSet {
        ArtefactSet::new(on.then(|| ACCESS_HOOKS_ARTEFACT.as_str().to_owned()))
    }

    #[test]
    fn native_access_is_refused_by_name_and_hooks_are_not() {
        let mut refusals = Refusals::new(TargetId::new("fastapi"));

        refuse_native_access(&artefacts_with_hooks(true), "The switch", &mut refusals);

        assert!(refusals.is_empty());

        refuse_native_access(&artefacts_with_hooks(false), "The switch", &mut refusals);

        let found = refusals.into_refusals();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "artefacts.accessHooks.unsupported");
        assert_eq!(found[0].member.as_deref(), Some("/artefacts/accessHooks"));
        assert!(found[0].message.starts_with("The switch is not generated"));
    }

    #[test]
    fn hooks_warn_is_refused_at_the_boot_check_hooks() {
        let mut refusals = Refusals::new(TargetId::new("fastapi"));

        refuse_hooks_warn(&mut refusals);

        let found = refusals.into_refusals();

        assert_eq!(found[0].code, "artefacts.bootCheck.hooks.warn.unsupported");
        assert_eq!(
            found[0].member.as_deref(),
            Some("/artefacts/bootCheck/hooks")
        );
    }
}
