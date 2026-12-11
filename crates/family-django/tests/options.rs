//! The options and artefact switches a Django target reads, each refusal as the 1.x target
//! worded it.

use seampact_family_django::{
    ACCESS_HOOKS_ARTEFACT, BOOT_CHECK_ARTEFACT, DjangoOptionsInput, DjangoTargetOptions,
    ROUTE_HELPERS_ARTEFACT, django_target_options,
};
use seampact_json::{JsonNumber, JsonObject, JsonValue};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::{FrameworkEtagMode, ResponsesMode};
use seampact_target::{ArtefactSet, FrameworkRouteCheck, HookBootCheck, Refusal, TargetId};

const TARGET: TargetId = TargetId::new("ninja");

fn artefacts_on(ids: &[&str]) -> ArtefactSet {
    ArtefactSet::new(ids.iter().map(|id| (*id).to_owned()))
}

fn every_artefact() -> ArtefactSet {
    artefacts_on(&[
        BOOT_CHECK_ARTEFACT.as_str(),
        ACCESS_HOOKS_ARTEFACT.as_str(),
        ROUTE_HELPERS_ARTEFACT.as_str(),
    ])
}

fn options_of(members: &[(&str, JsonValue)]) -> JsonObject {
    JsonObject::from_members(members.iter().cloned())
}

fn read(
    options: &JsonObject,
    artefacts: &ArtefactSet,
    hook_check: HookBootCheck,
    framework_routes: &FrameworkRouteCheck,
) -> (DjangoTargetOptions, Vec<Refusal>) {
    let mut refusals = Refusals::new(TARGET);
    let read = django_target_options(
        &DjangoOptionsInput {
            target: TARGET,
            own_options: &["views"],
            options,
            artefacts,
            hook_check,
            framework_routes,
        },
        &mut refusals,
    );

    (read, refusals.into_refusals())
}

fn read_options(options: &JsonObject) -> (DjangoTargetOptions, Vec<Refusal>) {
    read(
        options,
        &every_artefact(),
        HookBootCheck::Error,
        &FrameworkRouteCheck::DEFAULT,
    )
}

#[test]
fn an_entry_with_no_options_reads_the_defaults() {
    let (options, refusals) = read_options(&JsonObject::new());

    assert_eq!(options, DjangoTargetOptions::default());
    assert!(refusals.is_empty(), "{refusals:?}");
}

#[test]
fn the_written_options_and_switches_are_read() {
    let written = options_of(&[
        ("responses", JsonValue::text("warn")),
        ("bodyValidation", JsonValue::Bool(true)),
        ("frameworkEtag", JsonValue::text("keep")),
        ("catchAll", JsonValue::Bool(false)),
        ("views", JsonValue::text("async")),
    ]);
    let (options, refusals) = read(
        &written,
        &artefacts_on(&[BOOT_CHECK_ARTEFACT.as_str(), ACCESS_HOOKS_ARTEFACT.as_str()]),
        HookBootCheck::Off,
        &FrameworkRouteCheck::Off,
    );

    assert!(refusals.is_empty(), "{refusals:?}");
    assert_eq!(options.responses, ResponsesMode::Warn);
    assert!(options.body_validation);
    assert_eq!(options.framework_etag, FrameworkEtagMode::Keep);
    assert!(!options.catch_all);
    assert!(!options.route_helpers);
    assert!(options.boot_check.enabled);
    assert!(!options.boot_check.framework_routes);
    assert!(!options.boot_check.hooks);
}

#[test]
fn an_unknown_key_is_refused_by_name_with_the_keys_the_target_takes() {
    let (_, refusals) = read_options(&options_of(&[("color", JsonValue::text("red"))]));
    let [refusal] = refusals.as_slice() else {
        panic!("{refusals:?}");
    };

    assert_eq!(refusal.code, "options.unknown");
    assert_eq!(
        refusal.message,
        "The option 'color' is not one the ninja target knows; it takes 'handlers', 'indent', 'views', 'responses', 'bodyValidation', 'frameworkEtag', 'catchAll'."
    );
    assert_eq!(refusal.fix, "Remove 'color' from the target's `options`.");
    assert_eq!(refusal.member.as_deref(), Some("/options/color"));
}

#[test]
fn a_naming_option_and_the_layout_are_refused_by_name() {
    let (_, refusals) = read_options(&options_of(&[
        ("escape", JsonValue::text("underscore")),
        ("layout", JsonValue::text("flat")),
    ]));
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(
        codes,
        ["options.naming.unsupported", "options.layout.unsupported"]
    );
    assert_eq!(
        refusals[1].message,
        "The option 'layout' is set; the ninja target writes one package per api, the only layout it takes."
    );
}

#[test]
fn a_value_outside_its_set_is_refused_and_reads_as_the_default() {
    let (options, refusals) = read_options(&options_of(&[
        ("responses", JsonValue::text("loose")),
        ("catchAll", JsonValue::text("yes")),
    ]));
    let [responses, catch_all] = refusals.as_slice() else {
        panic!("{refusals:?}");
    };

    assert_eq!(options.responses, ResponsesMode::Strict);
    assert!(options.catch_all);
    assert_eq!(responses.code, "options.responses.invalid");
    assert_eq!(
        responses.message,
        "The option 'responses' is \"loose\", not one of 'strict', 'warn'."
    );
    assert_eq!(
        responses.fix,
        "Set 'responses' to 'strict' (the default) or another listed value."
    );
    assert_eq!(responses.member.as_deref(), Some("/options/responses"));
    assert_eq!(catch_all.code, "options.catchAll.invalid");
    assert_eq!(
        catch_all.message,
        "The option 'catchAll' is \"yes\", not true or false."
    );
    assert_eq!(
        catch_all.fix,
        "Set 'catchAll' to true or false (the default is true)."
    );
}

#[test]
fn handlers_other_than_per_resource_and_another_indent_wait_for_a_consumer() {
    let (_, refusals) = read_options(&options_of(&[
        ("handlers", JsonValue::text("perOperation")),
        ("indent", JsonValue::text("2")),
    ]));
    let [handlers, indent] = refusals.as_slice() else {
        panic!("{refusals:?}");
    };

    assert_eq!(handlers.code, "options.handlers.unsupported");
    assert!(
        handlers.message.starts_with(
            "The option 'handlers: \"perOperation\"' is not generated by the ninja target yet"
        ),
        "{}",
        handlers.message
    );
    assert_eq!(indent.code, "options.indent.unsupported");
    assert_eq!(indent.member.as_deref(), Some("/options/indent"));

    let (_, per_resource) = read_options(&options_of(&[
        ("handlers", JsonValue::text("perResource")),
        ("indent", JsonValue::Number(JsonNumber::from_i64(4))),
    ]));

    assert!(per_resource.is_empty(), "{per_resource:?}");
}

#[test]
fn native_access_and_hooks_warn_wait_for_a_consumer() {
    let (_, refusals) = read(
        &JsonObject::new(),
        &artefacts_on(&[
            BOOT_CHECK_ARTEFACT.as_str(),
            ROUTE_HELPERS_ARTEFACT.as_str(),
        ]),
        HookBootCheck::Warn,
        &FrameworkRouteCheck::DEFAULT,
    );
    let codes: Vec<&str> = refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect();

    assert_eq!(
        codes,
        [
            "artefacts.accessHooks.unsupported",
            "artefacts.bootCheck.hooks.warn.unsupported"
        ]
    );
    assert_eq!(
        refusals[0].message,
        "Native access instead of hooks ('accessHooks: false') is not generated by the ninja target yet: it waits for an app that needs it."
    );
}

#[test]
fn the_run_time_options_are_the_boundary_attributes_in_order() {
    let attributes: Vec<&str> = DjangoTargetOptions::default()
        .run_time_options()
        .iter()
        .map(|option| option.attribute)
        .collect();

    assert_eq!(
        attributes,
        [
            "responses",
            "body_validation",
            "framework_etag",
            "catch_all",
            "boot_check",
            "boot_check_framework_routes",
            "boot_check_hooks"
        ]
    );
}
