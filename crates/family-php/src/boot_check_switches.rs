//! Which checks the boot check runs (ADR 0012 and the entry's `artefacts.bootCheck`).

use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, FrameworkRouteCheck, HookBootCheck};

use crate::artefact_switches::BOOT_CHECK_ARTEFACT;

/// The checks the boot check runs: `bootCheck` on runs them all, `false` none, and the object
/// form turns `frameworkRoutes` or `hooks` off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootCheckSwitches {
    /// Whether the hooks check runs.
    pub hooks: bool,
    /// Whether the handlers check runs.
    pub handlers: bool,
    /// Whether the framework routes check runs.
    pub framework_routes: bool,
}

impl BootCheckSwitches {
    /// The switches of an entry, `None` when the boot check is off.
    #[must_use]
    pub fn of(
        artefacts: &ArtefactSet,
        hook_check: HookBootCheck,
        framework_routes: &FrameworkRouteCheck,
    ) -> Option<Self> {
        if !artefacts.is_on(BOOT_CHECK_ARTEFACT) {
            return None;
        }

        Some(Self {
            hooks: hook_check != HookBootCheck::Off,
            handlers: true,
            framework_routes: *framework_routes != FrameworkRouteCheck::Off,
        })
    }

    /// The switches as the boundary configuration writes them.
    #[must_use]
    pub fn to_json(self) -> JsonValue {
        JsonValue::object([
            ("hooks", JsonValue::Bool(self.hooks)),
            ("handlers", JsonValue::Bool(self.handlers)),
            ("frameworkRoutes", JsonValue::Bool(self.framework_routes)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use seampact_json::stringify_json;

    use super::*;

    fn artefacts_with(boot_check: bool) -> ArtefactSet {
        ArtefactSet::new(boot_check.then(|| BOOT_CHECK_ARTEFACT.as_str().to_owned()))
    }

    #[test]
    fn an_entry_with_the_boot_check_on_runs_every_check_by_default() {
        let switches = BootCheckSwitches::of(
            &artefacts_with(true),
            HookBootCheck::Error,
            &FrameworkRouteCheck::DEFAULT,
        );

        assert_eq!(
            switches,
            Some(BootCheckSwitches {
                hooks: true,
                handlers: true,
                framework_routes: true,
            })
        );
    }

    #[test]
    fn the_boot_check_off_has_no_switches_and_one_check_can_be_turned_off() {
        assert_eq!(
            BootCheckSwitches::of(
                &artefacts_with(false),
                HookBootCheck::Error,
                &FrameworkRouteCheck::DEFAULT
            ),
            None
        );

        let tuned = BootCheckSwitches::of(
            &artefacts_with(true),
            HookBootCheck::Off,
            &FrameworkRouteCheck::Off,
        )
        .expect("the boot check is on");

        assert_eq!(
            stringify_json(&tuned.to_json()),
            r#"{"hooks":false,"handlers":true,"frameworkRoutes":false}"#
        );
    }
}
