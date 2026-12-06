//! The artefact switches a PHP framework target reads (ADR 0023 and 0024 "Refused by name or
//! waiting").

use seampact_plan::server_forms::{ARTEFACT_SWITCH_FIX, Delivery, Refusals};
use seampact_target::{ArtefactDeclaration, ArtefactId, ArtefactSet, HookBootCheck, IrLocation};

/// The `bootCheck` artefact.
pub const BOOT_CHECK_ARTEFACT: ArtefactId = ArtefactId::new("bootCheck");

/// The `accessHooks` artefact.
pub const ACCESS_HOOKS_ARTEFACT: ArtefactId = ArtefactId::new("accessHooks");

/// The `routeHelpers` artefact.
pub const ROUTE_HELPERS_ARTEFACT: ArtefactId = ArtefactId::new("routeHelpers");

const ARTEFACTS_KEY: &str = "artefacts";
const HOOKS_KEY: &str = "hooks";

/// The artefacts of a PHP framework target whose boundary release is out: all on by default.
pub(crate) const RELEASED_ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::on(ACCESS_HOOKS_ARTEFACT),
    ArtefactDeclaration::on(ROUTE_HELPERS_ARTEFACT),
];

/// The artefacts of a target whose boundary release is pending: the boot check and the hooks
/// access are off by default, so a switch the entry turns on is a switch it wrote.
pub(crate) const PENDING_ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::off(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::off(ACCESS_HOOKS_ARTEFACT),
    ArtefactDeclaration::on(ROUTE_HELPERS_ARTEFACT),
];

/// What brings native access, `accessHooks: false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeAccessRelease {
    /// A named release of the target, such as `symfony-4`.
    Release(&'static str),
    /// Why it waits when no release brings it.
    Delivery(Delivery),
}

/// What an entry's artefact switches ask of a target that does not generate them all yet.
///
/// `bootCheck` and `accessHooks: true` come with the target's boundary release, `accessHooks:
/// false` with its native access release or, on a target that names none, waits for a consumer;
/// `routeHelpers` turns the route helpers on or off. Once the boundary release is out, only
/// `bootCheck.hooks: warn` waits.
///
/// The target declares the boot check and the hooks access on by default when its boundary
/// release is out and off by default while it is pending, so an
/// artefact in the other state than its default is a switch the entry wrote. An unknown artefact
/// is refused by the app config before the target runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArtefactSwitches {
    boundary_release: Option<&'static str>,
    native_access_release: NativeAccessRelease,
}

impl ArtefactSwitches {
    /// The switches of a target whose boundary release is `boundary_release` (`None` once the
    /// target generates the boot check and the hooks access) and whose native access comes with
    /// `native_access_release`.
    #[must_use]
    pub const fn new(
        boundary_release: Option<&'static str>,
        native_access_release: NativeAccessRelease,
    ) -> Self {
        Self {
            boundary_release,
            native_access_release,
        }
    }

    /// Whether the entry keeps the route helpers, on unless `routeHelpers: false`.
    #[must_use]
    pub fn route_helpers_on(artefacts: &ArtefactSet) -> bool {
        artefacts.is_on(ROUTE_HELPERS_ARTEFACT)
    }

    /// Refuses each switch the entry wrote that the target waits to generate.
    pub fn read(
        &self,
        artefacts: &ArtefactSet,
        hook_check: HookBootCheck,
        refusals: &mut Refusals,
    ) {
        for artefact in [BOOT_CHECK_ARTEFACT, ACCESS_HOOKS_ARTEFACT] {
            let Some(written) = self.written_value(artefacts, artefact) else {
                continue;
            };
            let at = IrLocation::root().below(&[ARTEFACTS_KEY, artefact.as_str()]);

            self.read_known(artefact, written, &at, refusals);
        }

        let hooks_warn_is_refused = self.boundary_release.is_none()
            && artefacts.is_on(BOOT_CHECK_ARTEFACT)
            && hook_check == HookBootCheck::Warn;

        if hooks_warn_is_refused {
            refuse_hooks_warn(refusals);
        }
    }

    // The value the entry wrote for `artefact`, when its state is not the target's default.
    fn written_value(&self, artefacts: &ArtefactSet, artefact: ArtefactId) -> Option<bool> {
        let is_on = artefacts.is_on(artefact);

        match self.boundary_release {
            Some(_) => is_on.then_some(true),
            None => (!is_on).then_some(false),
        }
    }

    fn read_known(
        &self,
        artefact: ArtefactId,
        written: bool,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) {
        let waits_for_native_access = artefact == ACCESS_HOOKS_ARTEFACT && !written;
        let switch = format!("The artefact switch '{artefact}: {written}'");
        let form = format!("{ARTEFACTS_KEY}.{artefact}");

        if waits_for_native_access {
            match self.native_access_release {
                NativeAccessRelease::Delivery(delivery) => {
                    refusals.waiting_with_fix(&form, &switch, at, delivery, ARTEFACT_SWITCH_FIX);
                }
                NativeAccessRelease::Release(release) => {
                    refusals.waiting_for_release(&form, &switch, at, release, ARTEFACT_SWITCH_FIX);
                }
            }

            return;
        }

        if let Some(release) = self.boundary_release {
            refusals.waiting_for_release(&form, &switch, at, release, ARTEFACT_SWITCH_FIX);
        }
    }
}

// `bootCheck.hooks: warn`, which a target whose boundary is out still refuses.
fn refuse_hooks_warn(refusals: &mut Refusals) {
    let at = IrLocation::root().below(&[ARTEFACTS_KEY, BOOT_CHECK_ARTEFACT.as_str(), HOOKS_KEY]);

    refusals.waiting_with_fix(
        "artefacts.bootCheck.hooks.warn",
        "'bootCheck.hooks: warn' (start with hooks missing)",
        &at,
        Delivery::Consumer,
        ARTEFACT_SWITCH_FIX,
    );
}

#[cfg(test)]
mod tests {
    use seampact_target::TargetId;

    use super::*;

    const PENDING: ArtefactSwitches =
        ArtefactSwitches::new(Some("symfony-2"), NativeAccessRelease::Release("symfony-4"));
    const RELEASED_FOR_AN_APP: ArtefactSwitches =
        ArtefactSwitches::new(None, NativeAccessRelease::Delivery(Delivery::Consumer));

    fn artefacts_on(ids: &[ArtefactId]) -> ArtefactSet {
        ArtefactSet::new(ids.iter().map(|id| id.as_str().to_owned()))
    }

    fn refused(
        switches: &ArtefactSwitches,
        artefacts: &ArtefactSet,
        hook_check: HookBootCheck,
    ) -> Vec<(String, String)> {
        let mut refusals = Refusals::new(TargetId::new("symfony"));

        switches.read(artefacts, hook_check, &mut refusals);

        refusals
            .into_refusals()
            .into_iter()
            .map(|refusal| (refusal.code, refusal.message))
            .collect()
    }

    #[test]
    fn a_switch_turned_on_waits_for_the_release_that_brings_it() {
        let everything = artefacts_on(&[
            BOOT_CHECK_ARTEFACT,
            ACCESS_HOOKS_ARTEFACT,
            ROUTE_HELPERS_ARTEFACT,
        ]);
        let found = refused(&PENDING, &everything, HookBootCheck::Error);
        let codes: Vec<&str> = found.iter().map(|(code, _)| code.as_str()).collect();

        assert_eq!(
            codes,
            [
                "artefacts.bootCheck.unsupported",
                "artefacts.accessHooks.unsupported"
            ]
        );
        assert!(
            found[0].1.contains("symfony-2 generates it"),
            "{}",
            found[0].1
        );
        assert!(found[0].1.contains("'bootCheck: true'"), "{}", found[0].1);
    }

    #[test]
    fn the_defaults_of_a_pending_target_are_not_a_written_switch() {
        let helpers_only = artefacts_on(&[ROUTE_HELPERS_ARTEFACT]);

        assert_eq!(
            refused(&PENDING, &helpers_only, HookBootCheck::Error),
            Vec::new()
        );
    }

    #[test]
    fn native_access_waits_for_its_own_release_or_its_delivery() {
        let access_off = artefacts_on(&[BOOT_CHECK_ARTEFACT, ROUTE_HELPERS_ARTEFACT]);
        let for_a_release = ArtefactSwitches::new(None, NativeAccessRelease::Release("symfony-4"));
        let release = refused(&for_a_release, &access_off, HookBootCheck::Error);
        let delivery = refused(&RELEASED_FOR_AN_APP, &access_off, HookBootCheck::Error);

        assert_eq!(release[0].0, "artefacts.accessHooks.unsupported");
        assert!(
            release[0].1.contains("symfony-4 generates it"),
            "{}",
            release[0].1
        );
        assert!(
            delivery[0].1.contains("it waits for an app that needs it"),
            "{}",
            delivery[0].1
        );
    }

    #[test]
    fn a_released_boundary_takes_the_boot_check_off_and_route_helpers_either_way() {
        let nothing_on = artefacts_on(&[ACCESS_HOOKS_ARTEFACT]);

        assert_eq!(
            refused(&RELEASED_FOR_AN_APP, &nothing_on, HookBootCheck::Off),
            Vec::new()
        );
        assert!(ArtefactSwitches::route_helpers_on(&artefacts_on(&[
            ROUTE_HELPERS_ARTEFACT
        ])));
        assert!(!ArtefactSwitches::route_helpers_on(&nothing_on));
    }

    #[test]
    fn a_released_boundary_still_refuses_hooks_warn_with_the_artefact_fix() {
        let everything = artefacts_on(&[
            BOOT_CHECK_ARTEFACT,
            ACCESS_HOOKS_ARTEFACT,
            ROUTE_HELPERS_ARTEFACT,
        ]);
        let mut refusals = Refusals::new(TargetId::new("laravel"));

        RELEASED_FOR_AN_APP.read(&everything, HookBootCheck::Warn, &mut refusals);

        let found = refusals.into_refusals();

        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "artefacts.bootCheck.hooks.warn.unsupported");
        assert_eq!(found[0].fix, ARTEFACT_SWITCH_FIX);
        assert_eq!(
            found[0].member.as_deref(),
            Some("/artefacts/bootCheck/hooks")
        );
        assert!(
            found[0]
                .message
                .contains("it waits for an app that needs it"),
            "{}",
            found[0].message
        );
    }
}
