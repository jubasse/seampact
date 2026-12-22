//! What a boot case expects of the sample app started with a misconfiguration.

use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{object_at, string_at};

use crate::member_checks::{refusal, strings_at};

const BOOT_MEMBERS: [&str; 3] = ["variant", "outcome", "diagnostic"];

/// The misconfiguration a boot case starts the sample app with (ADR 0015 "Boot tests").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BootVariant {
    /// The `tasks` api registers no authenticate hook for the identity `user`.
    MissingAuthenticateHook,
    /// The `tasks` api registers no decider at all.
    MissingDecider,
    /// The `tasks` api registers no scope resolver for the scope `channel`.
    MissingScopeResolver,
    /// The app binds no handler for the `tasks` api's `health` operation.
    MissingHandler,
    /// The app serves a framework route outside the contract that its config does not allow.
    UnlistedFrameworkRoute,
    /// The same route, allow-listed in the config with a reason.
    AllowListedFrameworkRoute,
    /// A framework route the config allow-lists by a pattern.
    PatternAllowListedFrameworkRoute,
    /// The framework route check is off and the unlisted route is served.
    FrameworkRouteCheckOff,
    /// The framework route check is off and the authenticate hook is missing.
    FrameworkRouteCheckOffMissingHook,
    /// The hook check is off and `health` is filtered out, without the authenticate hook.
    HookCheckOff,
    /// The hook check is off and the unlisted route is served.
    HookCheckOffUnlistedRoute,
    /// No handler for the `health` operation the filter leaves out.
    FilteredOutHandler,
    /// The app serves the `tasks` api under a prefix its mount does not state.
    MountMismatch,
}

impl BootVariant {
    const ALL: [Self; 13] = [
        Self::MissingAuthenticateHook,
        Self::MissingDecider,
        Self::MissingScopeResolver,
        Self::MissingHandler,
        Self::UnlistedFrameworkRoute,
        Self::AllowListedFrameworkRoute,
        Self::PatternAllowListedFrameworkRoute,
        Self::FrameworkRouteCheckOff,
        Self::FrameworkRouteCheckOffMissingHook,
        Self::HookCheckOff,
        Self::HookCheckOffUnlistedRoute,
        Self::FilteredOutHandler,
        Self::MountMismatch,
    ];

    /// The name a case file and a boot process use.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingAuthenticateHook => "missing-authenticate-hook",
            Self::MissingDecider => "missing-decider",
            Self::MissingScopeResolver => "missing-scope-resolver",
            Self::MissingHandler => "missing-handler",
            Self::UnlistedFrameworkRoute => "unlisted-framework-route",
            Self::AllowListedFrameworkRoute => "allow-listed-framework-route",
            Self::PatternAllowListedFrameworkRoute => "pattern-allow-listed-framework-route",
            Self::FrameworkRouteCheckOff => "framework-route-check-off",
            Self::FrameworkRouteCheckOffMissingHook => "framework-route-check-off-missing-hook",
            Self::HookCheckOff => "hook-check-off",
            Self::HookCheckOffUnlistedRoute => "hook-check-off-unlisted-route",
            Self::FilteredOutHandler => "filtered-out-handler",
            Self::MountMismatch => "mount-mismatch",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|variant| variant.as_str() == text)
    }
}

/// Whether the app starts, or refuses to and writes each diagnostic text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootExpectation {
    /// The app starts.
    Starts {
        /// How it is started.
        variant: BootVariant,
    },
    /// The app refuses to start.
    Refuses {
        /// How it is started.
        variant: BootVariant,
        /// The texts its output holds; never empty.
        diagnostic: Vec<String>,
    },
}

impl BootExpectation {
    /// The misconfiguration the app is started with.
    pub(crate) fn variant(&self) -> BootVariant {
        match self {
            Self::Starts { variant } | Self::Refuses { variant, .. } => *variant,
        }
    }

    pub(crate) fn read(value: Option<&JsonValue>) -> Result<Self, JsonReadError> {
        let boot = object_at(value, "/boot", Some(&BOOT_MEMBERS))?;
        let variant_name = string_at(boot.get("variant"), "/boot/variant")?;
        let outcome = string_at(boot.get("outcome"), "/boot/outcome")?;
        let Some(variant) = BootVariant::parse(variant_name) else {
            let known = BootVariant::ALL.map(BootVariant::as_str).join(", ");
            let reason = format!("not a boot variant; use one of {known}");

            return Err(refusal("/boot/variant", reason));
        };

        match outcome {
            "starts" if boot.contains_key("diagnostic") => Err(refusal(
                "/boot/diagnostic",
                "an app that starts writes no diagnostic",
            )),
            "starts" => Ok(Self::Starts { variant }),
            "refuses" => {
                let diagnostic = strings_at(boot.get("diagnostic"), "/boot/diagnostic")?;

                if diagnostic.is_empty() {
                    return Err(refusal(
                        "/boot/diagnostic",
                        "a refusal names its diagnostic with at least one text",
                    ));
                }

                Ok(Self::Refuses {
                    variant,
                    diagnostic,
                })
            }
            _ => Err(refusal(
                "/boot/outcome",
                "`outcome` is `starts` or `refuses`",
            )),
        }
    }
}
