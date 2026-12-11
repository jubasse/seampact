//! The artefacts a Python server target declares and what its entry's switches ask: the boot
//! check with its parts, the hooks access, the route helpers and the native docs.

use seampact_plan::server_forms::{ARTEFACT_SWITCH_FIX, Delivery, Refusals};
use seampact_target::{
    ArtefactDeclaration, ArtefactId, ArtefactSet, FrameworkRouteCheck, FrameworkRouteScope,
    HookBootCheck, IrLocation, NATIVE_DOCS_ARTEFACT,
};

use crate::boot_check_hooks::hooks_fail_the_boot;

/// The `bootCheck` artefact.
pub const BOOT_CHECK_ARTEFACT: ArtefactId = ArtefactId::new("bootCheck");

/// The `accessHooks` artefact.
pub const ACCESS_HOOKS_ARTEFACT: ArtefactId = ArtefactId::new("accessHooks");

/// The `routeHelpers` artefact.
pub const ROUTE_HELPERS_ARTEFACT: ArtefactId = ArtefactId::new("routeHelpers");

/// The artefacts a Python server target declares: the boot check, the hooks access and the route
/// helpers on by default, the native docs off.
pub const PYTHON_SERVER_ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::on(ACCESS_HOOKS_ARTEFACT),
    ArtefactDeclaration::on(ROUTE_HELPERS_ARTEFACT),
    ArtefactDeclaration::off(NATIVE_DOCS_ARTEFACT),
];

/// What the boot check does about the app's routes outside the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameworkRoutesCheck {
    /// The routes that can serve a path under one of the contract's base paths.
    On,
    /// No framework route is checked.
    Off,
    /// Every app route is checked.
    Strict,
}

impl FrameworkRoutesCheck {
    /// The member of the runtime enum the placement names.
    #[must_use]
    pub const fn runtime_member(self) -> &'static str {
        match self {
            Self::On => "ON",
            Self::Off => "OFF",
            Self::Strict => "STRICT",
        }
    }
}

/// What the boot check does about a missing hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HooksCheck {
    /// A missing hook fails the boot.
    Error,
    /// A missing hook is not checked.
    Off,
}

impl HooksCheck {
    /// The member of the runtime enum the placement names.
    #[must_use]
    pub const fn runtime_member(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Off => "OFF",
        }
    }
}

/// The boot check of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootCheckSwitches {
    /// Whether the boot check runs.
    pub enabled: bool,
    /// Its check of the app's routes.
    pub framework_routes: FrameworkRoutesCheck,
    /// Its check of the hooks.
    pub hooks: HooksCheck,
}

/// The artefact switches of an entry, read once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PythonArtefactSwitches {
    /// The boot check.
    pub boot_check: BootCheckSwitches,
    /// Whether the route helpers module is written.
    pub route_helpers: bool,
    /// Whether the seampact operation objects of the framework's document are written.
    pub native_docs: bool,
}

impl PythonArtefactSwitches {
    /// The switches of an entry; `accessHooks: false` and `bootCheck.hooks: warn` are refused by
    /// name, the first read as on and the second as `error`.
    pub fn read(
        artefacts: &ArtefactSet,
        hook_check: HookBootCheck,
        framework_routes: &FrameworkRouteCheck,
        refusals: &mut Refusals,
    ) -> Self {
        if !artefacts.is_on(ACCESS_HOOKS_ARTEFACT) {
            refusals.waiting_with_fix(
                "artefacts.accessHooks",
                "The artefact switch 'accessHooks: false'",
                &IrLocation::root().below(&["artefacts", ACCESS_HOOKS_ARTEFACT.as_str()]),
                Delivery::Consumer,
                ARTEFACT_SWITCH_FIX,
            );
        }

        Self {
            boot_check: boot_check_of(artefacts, hook_check, framework_routes, refusals),
            route_helpers: artefacts.is_on(ROUTE_HELPERS_ARTEFACT),
            native_docs: artefacts.is_on(NATIVE_DOCS_ARTEFACT),
        }
    }
}

// A boot check switched off keeps the parts at their defaults, as `bootCheck: false` reads.
fn boot_check_of(
    artefacts: &ArtefactSet,
    hook_check: HookBootCheck,
    framework_routes: &FrameworkRouteCheck,
    refusals: &mut Refusals,
) -> BootCheckSwitches {
    if !artefacts.is_on(BOOT_CHECK_ARTEFACT) {
        return BootCheckSwitches {
            enabled: false,
            framework_routes: FrameworkRoutesCheck::Off,
            hooks: HooksCheck::Error,
        };
    }

    let hooks = if hooks_fail_the_boot(hook_check, refusals) {
        HooksCheck::Error
    } else {
        HooksCheck::Off
    };

    BootCheckSwitches {
        enabled: true,
        framework_routes: framework_routes_check_of(framework_routes),
        hooks,
    }
}

fn framework_routes_check_of(check: &FrameworkRouteCheck) -> FrameworkRoutesCheck {
    match check {
        FrameworkRouteCheck::Off => FrameworkRoutesCheck::Off,
        FrameworkRouteCheck::On {
            scope: FrameworkRouteScope::Strict,
            ..
        } => FrameworkRoutesCheck::Strict,
        FrameworkRouteCheck::On {
            scope: FrameworkRouteScope::Contract,
            ..
        } => FrameworkRoutesCheck::On,
    }
}
