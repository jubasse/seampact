//! The PHP server adapter through the public API: metadata, options and the prelude's refusals.

use seampact_family_php::{
    HandlerAccessPlacement, LARAVEL_RUNTIME, NativeAccessRelease, PhpFramework, PhpFrameworkRow,
    PhpGenerateInput, PhpServer, PhpTargetIdioms, no_validation_attributes, refusal_code,
};
use seampact_json::JsonValue;
use seampact_plan::server_forms::Delivery;
use seampact_target::{
    ArtefactSet, BasePathRouting, CodeLanguage, CompatibilityKey, GenerateRequest, Generated,
    GeneratedFile, Generator, Refused, TargetDefinition, TargetFailure, TargetId,
};
use seampact_target_testing::{TestResult, json_at_mut, reference_ir, reference_ir_with};

const OWN_CODES: &[&str] = &["options.routes.invalid"];

#[expect(clippy::unnecessary_wraps, reason = "the signature of PhpGenerate")]
fn write_the_namespace(input: &PhpGenerateInput<'_>) -> Result<Generated, TargetFailure> {
    Ok(Generated {
        files: vec![GeneratedFile {
            path: "namespace.txt".to_owned(),
            contents: input.input.output_namespace.unwrap_or_default().to_owned(),
        }],
        warnings: Vec::new(),
    })
}

static FRAMEWORK: PhpFramework = PhpFramework::new(PhpFrameworkRow {
    id: TargetId::new("laravel"),
    compatibility_package: "seampact/laravel",
    boundary_release: None,
    native_access_release: NativeAccessRelease::Delivery(Delivery::Consumer),
    releases: &[],
    handler_access_placement: HandlerAccessPlacement::Request,
    idioms: PhpTargetIdioms {
        exception_interfaces: &[],
        native_page_classes: &[],
        hook_registration: "tag it",
        validation_attributes: no_validation_attributes,
    },
    runtime: &LARAVEL_RUNTIME,
    own_option_keys: &["routes"],
    own_refusal_codes: OWN_CODES,
    base_paths: BasePathRouting::Shared,
    framework_docs_off_fix: None,
    generate: write_the_namespace,
});

static SERVER: PhpServer = PhpServer {
    framework: &FRAMEWORK,
};

#[test]
fn the_metadata_is_a_server_over_the_http_operation_kind_with_the_php_artefacts() {
    let metadata = Generator::metadata(&SERVER);
    let artefacts: Vec<&str> = metadata
        .artefacts
        .iter()
        .map(|artefact| artefact.id.as_str())
        .collect();

    assert_eq!(metadata.id.as_str(), "laravel");
    assert_eq!(metadata.ir_support.kinds, ["httpOperation"]);
    assert_eq!(
        metadata.compatibility,
        Some(CompatibilityKey::Native {
            language: CodeLanguage::Php,
            package: "seampact/laravel"
        })
    );
    assert_eq!(artefacts, ["bootCheck", "accessHooks", "routeHelpers"]);
    assert_eq!(metadata.refusal_codes.own, Some(OWN_CODES));
    assert!(
        metadata
            .refusal_codes
            .shared
            .iter()
            .any(|codes| codes.contains(&refusal_code::OPTIONS_INDENT_INVALID))
    );
}

#[test]
fn the_options_are_the_shared_ones_and_the_targets_own_keys_raw() -> TestResult {
    let raw = JsonValue::object([("routes", JsonValue::text("file"))]);
    let options = SERVER.parse_options(Some(&raw))?;

    assert_eq!(options.indent_spaces, 4);
    assert_eq!(options.own.get("routes"), Some(&JsonValue::text("file")));

    let unknown = JsonValue::object([("namespace", JsonValue::text("App"))]);

    assert!(matches!(
        SERVER.parse_options(Some(&unknown)),
        Err(TargetFailure::Refused(Refused(refusals))) if refusals[0].code == "options.unknown"
    ));

    Ok(())
}

#[test]
fn a_waiting_switch_is_refused_before_anything_is_written() -> TestResult {
    let ir = reference_ir("tasks")?;
    let boot_check_only = ArtefactSet::new(["bootCheck".to_owned(), "routeHelpers".to_owned()]);
    let failure = Generator::generate(
        &SERVER,
        &GenerateRequest::new(&ir).with_artefacts(&boot_check_only),
    )
    .expect_err("accessHooks is switched off");
    let TargetFailure::Refused(Refused(refusals)) = failure else {
        panic!("expected a refusal, got {failure:?}");
    };

    assert_eq!(refusals[0].code, "artefacts.accessHooks.unsupported");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/artefacts/accessHooks")
    );

    Ok(())
}

#[test]
fn the_default_of_a_principal_member_is_refused() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        json_at_mut(document, "/schemas/UserPrincipal/properties/0")?["default"] = "ada".into();

        Ok(())
    })?;
    let everything = every_artefact();
    let failure = Generator::generate(
        &SERVER,
        &GenerateRequest::new(&ir)
            .with_artefacts(&everything)
            .with_output_namespace(Some("App\\Generated")),
    )
    .expect_err("no generated class fills the default in");
    let TargetFailure::Refused(Refused(refusals)) = failure else {
        panic!("expected a refusal, got {failure:?}");
    };

    assert_eq!(refusals.len(), 1, "{refusals:?}");
    assert_eq!(refusals[0].code, "property.default.unsupported");
    assert_eq!(
        refusals[0].member.as_deref(),
        Some("/schemas/UserPrincipal/properties/0/default")
    );

    Ok(())
}

#[test]
fn a_run_with_nothing_refused_reaches_the_rows_generate_with_its_namespace() -> TestResult {
    let ir = reference_ir("tasks")?;
    let everything = every_artefact();
    let generated = Generator::generate(
        &SERVER,
        &GenerateRequest::new(&ir)
            .with_artefacts(&everything)
            .with_output_namespace(Some("App\\Generated")),
    )?;

    assert_eq!(generated.files[0].contents, "App\\Generated");

    Ok(())
}

#[test]
fn a_run_without_a_namespace_fails_internally_naming_it() -> TestResult {
    let ir = reference_ir("tasks")?;
    let everything = every_artefact();
    let failure = Generator::generate(
        &SERVER,
        &GenerateRequest::new(&ir).with_artefacts(&everything),
    )
    .expect_err("the request carries no namespace");

    assert!(
        matches!(&failure, TargetFailure::Internal(error) if error.to_string().contains("PSR-4 namespace")),
        "{failure:?}"
    );

    Ok(())
}

fn every_artefact() -> ArtefactSet {
    ArtefactSet::new([
        "bootCheck".to_owned(),
        "accessHooks".to_owned(),
        "routeHelpers".to_owned(),
    ])
}
