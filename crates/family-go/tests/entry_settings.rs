//! What a Go server entry may ask: the refusals of its options and artefact switches.

use seampact_family_go::{
    GoEntry, GoFramework, GoPackage, ServerPackage, ServerSettings, go_names, read_entry_settings,
    refusal_code, server_package,
};
use seampact_json::{JsonObject, JsonValue};
use seampact_naming::IdentifierOptions;
use seampact_plan::server_forms::Refusals;
use seampact_target::{
    ArtefactSet, FrameworkRouteCheck, FrameworkRouteScope, HookBootCheck, RouteCheckOrigin,
    TargetId,
};
use seampact_target_testing::{TestResult, reference_ir};
use serde_json::{Value, json};

const TARGET: TargetId = TargetId::new("echo");
const WRAPPER: &str = "`api.ErrorHandler`";
const DEFAULT_ARTEFACTS: [&str; 2] = ["accessHooks", "bootCheck"];

fn options(written: Value) -> TestResult<JsonObject> {
    let value: JsonValue = serde_json::from_value(written)?;

    Ok(value
        .as_object()
        .cloned()
        .ok_or("the options are no object")?)
}

/// Each refusal of the entry as `code at member: fix`.
fn refused(
    written: Value,
    artefacts: &[&str],
    hook_check: HookBootCheck,
) -> TestResult<Vec<String>> {
    let options = options(written)?;
    let artefacts = ArtefactSet::new(artefacts.iter().map(|id| (*id).to_owned()));
    let mut refusals = Refusals::new(TARGET);
    let entry = GoEntry {
        options: &options,
        artefacts: &artefacts,
        hook_check,
    };

    read_entry_settings(TARGET, &entry, WRAPPER, &mut refusals);

    Ok(refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| {
            format!(
                "{} at {}: {}",
                refusal.code,
                refusal.member.unwrap_or_default(),
                refusal.fix
            )
        })
        .collect())
}

fn refused_options(written: Value) -> TestResult<Vec<String>> {
    refused(written, &DEFAULT_ARTEFACTS, HookBootCheck::Error)
}

/// The codes and places of [`refused`], without the fixes.
fn places(refused: &[String]) -> Vec<&str> {
    refused
        .iter()
        .filter_map(|refusal| refusal.split(':').next())
        .collect()
}

#[test]
fn an_entry_without_options_is_accepted() -> TestResult {
    assert_eq!(refused_options(json!({}))?, Vec::<String>::new());

    Ok(())
}

#[test]
fn the_options_a_go_target_reads_are_accepted() -> TestResult {
    let written = json!({
        "package": "tasks",
        "suffixes": { "input": "request" },
        "escape": { "position": "suffix", "text": "Of" },
    });

    assert_eq!(refused_options(written)?, Vec::<String>::new());

    Ok(())
}

#[test]
fn the_option_catch_all_is_refused_and_its_fix_names_the_wrapper() -> TestResult {
    for written in [true, false] {
        assert_eq!(
            refused_options(json!({ "catchAll": written }))?,
            [
                "options.catchAll.unsupported at /catchAll: Remove 'catchAll', and install `api.ErrorHandler` or leave it out."
            ],
            "catchAll: {written}"
        );
    }

    Ok(())
}

#[test]
fn the_option_hooks_is_refused_since_the_package_imports_the_published_core() -> TestResult {
    assert_eq!(
        refused_options(json!({ "hooks": "vendored" }))?,
        [
            "options.hooks.unsupported at /hooks: Remove 'hooks': the package imports the published core."
        ]
    );

    Ok(())
}

#[test]
fn the_options_of_the_reply_check_are_refused() -> TestResult {
    let refused = refused_options(json!({ "responses": "strip", "bodyValidation": "app" }))?;

    assert_eq!(
        places(&refused),
        [
            "options.responses.unsupported at /responses",
            "options.bodyValidation.unsupported at /bodyValidation",
        ]
    );

    Ok(())
}

#[test]
fn an_unknown_option_is_refused_by_name() -> TestResult {
    let refused = refused_options(json!({ "handlers": "perResource" }))?;

    assert_eq!(places(&refused), ["options.unknown at /handlers"]);

    Ok(())
}

#[test]
fn a_naming_option_other_than_the_two_taken_is_unknown() -> TestResult {
    let refused = refused_options(json!({ "enumCase": "upper" }))?;

    assert_eq!(places(&refused), ["options.unknown at /enumCase"]);

    Ok(())
}

#[test]
fn a_hook_boot_check_other_than_error_is_refused() -> TestResult {
    for level in [HookBootCheck::Warn, HookBootCheck::Off] {
        assert_eq!(
            refused(json!({}), &DEFAULT_ARTEFACTS, level)?,
            [
                "artefacts.bootCheck.hooks.unsupported at /artefacts/bootCheck/hooks: Remove 'artefacts.bootCheck.hooks': a missing hook does not compile."
            ],
            "level {level:?}"
        );
    }

    Ok(())
}

#[test]
fn a_boot_check_switched_off_is_refused() -> TestResult {
    let refused = refused(json!({}), &["accessHooks"], HookBootCheck::Off)?;

    assert_eq!(
        places(&refused),
        ["artefacts.bootCheck.unsupported at /artefacts/bootCheck"]
    );

    Ok(())
}

#[test]
fn native_access_is_refused() -> TestResult {
    let refused = refused(json!({}), &["bootCheck"], HookBootCheck::Error)?;

    assert_eq!(
        places(&refused),
        ["artefacts.accessHooks.unsupported at /artefacts/accessHooks"]
    );

    Ok(())
}

#[test]
fn framework_routes_are_accepted() -> TestResult {
    let ir = reference_ir("tasksDevices")?;
    let mut refusals = Refusals::new(TARGET);
    let names = go_names(&ir, &IdentifierOptions::default(), &mut refusals)?;
    let strict = FrameworkRouteCheck::On {
        allowed: Vec::new(),
        scope: FrameworkRouteScope::Strict,
        origin: RouteCheckOrigin::Written,
    };
    let package = ServerPackage {
        name: "tasksdevices",
        schemas_path: "example.com/app/tasksdevices/schemas",
    };
    let settings = ServerSettings {
        mount: "/api",
        framework: GoFramework {
            context_type: "*http.Request",
            context_package: GoPackage::Standard("net/http"),
            set_context: "*c = *c.WithContext(ctx)",
        },
        framework_routes: &strict,
    };
    let files = server_package(&ir, &names, package, settings, &mut refusals)?;

    assert_eq!(refusals.into_refusals(), []);
    assert!(
        files
            .get("contracts.go")
            .is_some_and(|contracts| contracts.contains("seampact.FrameworkRoutesStrict")),
        "the contract keeps the check the entry asks"
    );

    Ok(())
}

#[test]
fn every_code_of_the_family_is_listed_once_and_none_is_the_plans() {
    let mut listed: Vec<&str> = refusal_code::ALL.to_vec();

    listed.extend(seampact_plan::refusal_code::ALL);

    let total = listed.len();

    listed.sort_unstable();
    listed.dedup();

    assert_eq!(listed.len(), total);
}
