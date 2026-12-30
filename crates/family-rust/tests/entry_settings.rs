//! What a Rust server entry may ask, and the refusal of the rest by code and member.

use seampact_family_rust::{RustEntry, UnknownPaths, read_entry_settings};
use seampact_json::JsonValue;
use seampact_plan::server_forms::Refusals;
use seampact_target::{
    ACCESS_HOOKS_ARTEFACT, ArtefactSet, BOOT_CHECK_ARTEFACT, FrameworkRouteAllowance,
    FrameworkRouteCheck, FrameworkRouteScope, HookBootCheck, RouteCheckOrigin, TargetId,
};
use seampact_target_testing::TestResult;
use serde_json::json;

/// Who takes unknown paths, and each refusal's code and member.
type Read = (UnknownPaths, Vec<(String, String)>);

/// What `read_entry_settings` answers for an entry.
fn read(
    options: serde_json::Value,
    artefacts: &[&str],
    hook_check: HookBootCheck,
    framework_routes: &FrameworkRouteCheck,
) -> TestResult<Read> {
    let JsonValue::Object(options) = JsonValue::try_from(options)? else {
        return Err("the options are no object".into());
    };
    let artefacts = ArtefactSet::new(artefacts.iter().map(|id| (*id).to_owned()));
    let mut refusals = Refusals::new(TargetId::new("axum"));
    let unknown_paths = read_entry_settings(
        TargetId::new("axum"),
        &RustEntry {
            options: &options,
            artefacts: &artefacts,
            hook_check,
            framework_routes,
        },
        &mut refusals,
    );
    let found = refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| (refusal.code, refusal.member.unwrap_or_default()))
        .collect();

    Ok((unknown_paths, found))
}

fn every_artefact() -> [&'static str; 2] {
    [BOOT_CHECK_ARTEFACT.as_str(), ACCESS_HOOKS_ARTEFACT.as_str()]
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(code, member)| ((*code).to_owned(), (*member).to_owned()))
        .collect()
}

fn read_options(options: serde_json::Value) -> TestResult<Read> {
    read(
        options,
        &every_artefact(),
        HookBootCheck::Error,
        &FrameworkRouteCheck::DEFAULT,
    )
}

#[test]
fn an_entry_that_writes_nothing_or_the_defaults_is_accepted() -> TestResult {
    for options in [
        json!({}),
        json!({"catchAll": true, "handlers": "perResource"}),
    ] {
        assert_eq!(
            read_options(options)?,
            (UnknownPaths::AnsweredByApi, Vec::new())
        );
    }

    assert_eq!(
        read_options(json!({"catchAll": false}))?,
        (UnknownPaths::LeftToApp, Vec::new())
    );

    Ok(())
}

#[test]
fn each_option_the_target_does_not_take_is_refused_by_name() -> TestResult {
    let (unknown_paths, found) = read_options(json!({
        "responses": "warn",
        "bodyValidation": true,
        "frameworkEtag": "keep",
        "suffixes": {},
        "handlers": "perOperation",
        "catchAll": "no",
        "other": 1,
    }))?;

    assert_eq!(unknown_paths, UnknownPaths::AnsweredByApi);
    assert_eq!(
        found,
        pairs(&[
            ("options.responses.unsupported", "/responses"),
            ("options.bodyValidation.unsupported", "/bodyValidation"),
            ("options.frameworkEtag.unsupported", "/frameworkEtag"),
            ("options.naming.unsupported", "/suffixes"),
            ("options.handlers.unsupported", "/handlers"),
            ("options.unknown", "/other"),
            ("options.catchAll.invalid", "/catchAll"),
        ])
    );

    Ok(())
}

#[test]
fn each_artefact_switch_that_is_not_generated_is_refused_by_name() -> TestResult {
    let cases = [
        (
            vec![BOOT_CHECK_ARTEFACT.as_str()],
            HookBootCheck::Error,
            (
                "artefacts.accessHooks.unsupported",
                "/artefacts/accessHooks",
            ),
        ),
        (
            vec![ACCESS_HOOKS_ARTEFACT.as_str()],
            HookBootCheck::Error,
            ("artefacts.bootCheck.unsupported", "/artefacts/bootCheck"),
        ),
        (
            every_artefact().to_vec(),
            HookBootCheck::Warn,
            (
                "artefacts.bootCheck.hooks.warn.unsupported",
                "/artefacts/bootCheck/hooks",
            ),
        ),
        (
            every_artefact().to_vec(),
            HookBootCheck::Off,
            (
                "artefacts.bootCheck.hooks.off.unsupported",
                "/artefacts/bootCheck/hooks",
            ),
        ),
    ];

    for (artefacts, hook_check, expected) in cases {
        let (_, found) = read(
            json!({}),
            &artefacts,
            hook_check,
            &FrameworkRouteCheck::DEFAULT,
        )?;

        assert_eq!(found, pairs(&[expected]), "{artefacts:?} {hook_check:?}");
    }

    Ok(())
}

#[test]
fn a_framework_route_check_the_entry_asks_is_refused_by_the_key_it_wrote() -> TestResult {
    let allowance = FrameworkRouteAllowance {
        method: None,
        path: "/health".to_owned(),
        reason: "the probe".to_owned(),
    };
    let cases = [
        (
            vec![allowance],
            RouteCheckOrigin::Default,
            ("frameworkRoutes.unsupported", "/frameworkRoutes"),
        ),
        (
            Vec::new(),
            RouteCheckOrigin::Written,
            (
                "artefacts.bootCheck.frameworkRoutes.unsupported",
                "/artefacts/bootCheck/frameworkRoutes",
            ),
        ),
    ];

    for (allowed, origin, expected) in cases {
        let check = FrameworkRouteCheck::On {
            allowed,
            scope: FrameworkRouteScope::Contract,
            origin,
        };
        let (_, found) = read(json!({}), &every_artefact(), HookBootCheck::Error, &check)?;

        assert_eq!(found, pairs(&[expected]));
    }

    let (_, found) = read(
        json!({}),
        &every_artefact(),
        HookBootCheck::Error,
        &FrameworkRouteCheck::Off,
    )?;

    assert_eq!(found, Vec::new());

    Ok(())
}
