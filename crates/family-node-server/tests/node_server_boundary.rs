//! The Node server boundary: what its entry refuses, the files it writes, and the docs and own
//! validators of a framework that has them.

#[allow(dead_code, reason = "each test file uses part of the shared helpers")]
mod support;

use seampact_family_node_server::{
    FrameworkArtefacts, FrameworkModuleInput, FrameworkRow, HONO, HONO_FRAMEWORK,
    NODE_SERVER_CONSUMES, NativeDocsPlacement, NodeFramework, OwnValidators, OwnValidatorsOutcome,
    SERVER_RUNTIME_PACKAGE, native_docs_files, node_server_metadata, own_validators_library,
    write_own_validators,
};
use seampact_family_validators::ValidatorsOptions;
use seampact_ir::{ContractIr, OperationId};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactSet, BasePathRouting, CompatibilityMatrix, GENERATOR_VERSION, GenerateRequest,
    Generated, Generator, ImportSpecifierStyle, InstalledRuntimes, LinkKind, LinkLocation, LinkSet,
    NativeDocsDocument, Refusal, TargetFailure, TargetId,
};
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir_with, refusals_of,
};
use serde_json::json;
use support::{tasks_ir, types_link, validators_descriptor, validators_link};

fn runtimes(version: JsonValue) -> InstalledRuntimes {
    let mut installed = InstalledRuntimes::default();

    installed.insert(SERVER_RUNTIME_PACKAGE.to_owned(), version);

    installed
}

fn links(ir: &ContractIr) -> TestResult<LinkSet> {
    let mut links = LinkSet::default();

    links.insert(LinkKind::Types, types_link(ir)?);
    links.insert(
        LinkKind::Validators,
        validators_link(ir, "standard-schema")?,
    );

    Ok(links)
}

fn artefacts(ids: &[&str]) -> ArtefactSet {
    ArtefactSet::new(ids.iter().map(|id| (*id).to_owned()))
}

fn generate_hono(
    ir: &ContractIr,
    links: &LinkSet,
    artefacts: &ArtefactSet,
    installed: &InstalledRuntimes,
) -> Result<Generated, TargetFailure> {
    HONO.generate(
        &GenerateRequest::new(ir)
            .with_links(links)
            .with_artefacts(artefacts)
            .with_installed_runtimes(installed),
    )
}

fn codes(refusals: &[Refusal]) -> Vec<&str> {
    refusals
        .iter()
        .map(|refusal| refusal.code.as_str())
        .collect()
}

#[test]
fn writes_the_routes_handlers_hooks_framework_module_and_index() -> TestResult {
    let ir = tasks_ir()?;
    let generated = generate_hono(
        &ir,
        &links(&ir)?,
        &artefacts(&["boundary", "index"]),
        &runtimes(JsonValue::text(GENERATOR_VERSION)),
    )?;
    let paths: Vec<&str> = generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();

    assert_eq!(
        paths,
        [
            "routes.ts",
            "handlers.ts",
            "hooks.ts",
            "hono.ts",
            "index.ts"
        ]
    );
    assert_eq!(
        generated.files[4].contents,
        "export * from \"./hono.js\";\nexport * from \"./handlers.js\";\nexport * from \"./hooks.js\";\n"
    );
    assert!(
        generated.files[3]
            .contents
            .starts_with("import { createHonoBoundary } from \"@seampact/server-runtime/hono\";\n")
    );

    Ok(())
}

#[test]
fn leaves_the_index_off_and_writes_nothing_with_the_boundary_off() -> TestResult {
    let ir = tasks_ir()?;
    let installed = runtimes(JsonValue::text(GENERATOR_VERSION));
    let without_index = generate_hono(&ir, &links(&ir)?, &artefacts(&["boundary"]), &installed)?;
    let nothing = generate_hono(&ir, &links(&ir)?, &artefacts(&[]), &installed)?;

    assert_eq!(without_index.files.len(), 4);
    assert_eq!(nothing.files, vec![]);

    Ok(())
}

#[test]
fn refuses_a_boundary_without_validators_when_the_target_writes_none() -> TestResult {
    let ir = tasks_ir()?;
    let mut given = links(&ir)?;

    given.validators = None;

    let failure = generate_hono(
        &ir,
        &given,
        &artefacts(&["boundary"]),
        &runtimes(JsonValue::text(GENERATOR_VERSION)),
    )
    .err()
    .ok_or("generated")?;
    let refusals = refusals_of(failure)?;

    assert_eq!(codes(&refusals), ["artefact.validators.needed"]);

    Ok(())
}

#[test]
fn refuses_a_runtime_that_is_missing_or_of_another_minor() -> TestResult {
    let ir = tasks_ir()?;
    let given = links(&ir)?;
    let on = artefacts(&["boundary"]);

    for (installed, code) in [
        (JsonValue::Null, "runtime.missing"),
        (JsonValue::text("1.0.0"), "runtime.version-mismatch"),
    ] {
        let failure = generate_hono(&ir, &given, &on, &runtimes(installed))
            .err()
            .ok_or("generated")?;

        assert_eq!(codes(&refusals_of(failure)?), [code]);
    }

    Ok(())
}

#[test]
fn a_runtime_the_run_planning_did_not_read_is_an_internal_error() -> TestResult {
    let ir = tasks_ir()?;
    let failure = generate_hono(
        &ir,
        &links(&ir)?,
        &artefacts(&["boundary"]),
        &InstalledRuntimes::NONE,
    )
    .err()
    .ok_or("generated")?;

    assert!(matches!(failure, TargetFailure::Internal(_)));

    Ok(())
}

fn refusals_of_archive_path(path: &str) -> TestResult<Vec<Refusal>> {
    let mut archive_index = 0;
    let ir = reference_ir_with("tasks", |document| {
        archive_index = operation_index(document, "archiveTask")?;
        *json_at_mut(document, &format!("/operations/{archive_index}/path"))? = json!(path);

        Ok(())
    })?;
    let failure = generate_hono(
        &ir,
        &links(&ir)?,
        &artefacts(&["boundary"]),
        &runtimes(JsonValue::text(GENERATOR_VERSION)),
    )
    .err()
    .ok_or("generated")?;

    let refusals = refusals_of(failure)?;
    let first = refusals.first().ok_or("no refusal")?;

    assert_eq!(
        first.member.as_deref(),
        Some(format!("/operations/{archive_index}/path").as_str())
    );
    assert_eq!(
        first.operation.as_ref().map(OperationId::as_str),
        Some("archiveTask")
    );

    Ok(refusals)
}

#[test]
fn hono_refuses_a_segment_that_mixes_a_placeholder_with_literal_text() -> TestResult {
    let refusals = refusals_of_archive_path("/v1/channels/{channelId}/tasks/{taskId}:archive")?;

    assert_eq!(codes(&refusals), ["path.segment.mixed.unsupported"]);

    Ok(())
}

#[test]
fn hono_refuses_a_static_segment_that_starts_with_a_colon_or_holds_a_star() -> TestResult {
    for path in [
        "/v1/channels/{channelId}/:batch",
        "/v1/channels/{channelId}/tasks*",
    ] {
        let refusals = refusals_of_archive_path(path)?;

        assert_eq!(
            codes(&refusals),
            ["path.segment.literal.unsupported"],
            "{path}"
        );
    }

    Ok(())
}

#[test]
fn a_target_with_no_own_docs_declares_no_native_docs_artefact() -> TestResult {
    let ir = tasks_ir()?;
    let failure = generate_hono(
        &ir,
        &links(&ir)?,
        &artefacts(&["boundary", "index", "nativeDocs"]),
        &runtimes(JsonValue::text(GENERATOR_VERSION)),
    )
    .err()
    .ok_or("generated")?;
    let refusals = refusals_of(failure)?;

    assert_eq!(codes(&refusals), ["artefact.unknown"]);
    assert!(refusals[0].message.contains("'nativeDocs'"));
    assert_eq!(
        HONO.metadata().framework_docs_off_fix,
        Some("this framework writes no document of its own; remove the key")
    );

    Ok(())
}

const DOCS_MODULE: &str = "fake-docs";

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature of a framework module source"
)]
fn fake_framework_module(
    _input: &FrameworkModuleInput<'_>,
    _refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    Ok(String::new())
}

#[expect(clippy::unnecessary_wraps, reason = "the signature of a docs source")]
fn fake_docs_source(
    _ir: &ContractIr,
    contract: &seampact_family_node_server::NativeDocsContract<'_>,
    _refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    Ok(format!("// {} operations\n", contract.operations.len()))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature of an own validators source"
)]
fn refusing_own_validators(
    _ir: &ContractIr,
    refusals: &mut Vec<Refusal>,
    _options: ValidatorsOptions,
    _style: ImportSpecifierStyle,
) -> Result<Option<OwnValidators>, TargetFailure> {
    refusals.push(Refusal::new("a.refusal", "twice", "fix"));
    refusals.push(Refusal::new("a.refusal", "twice", "fix"));

    Ok(None)
}

const FAKE_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("fake"),
    package: "@seampact/codegen-hono",
    artefacts: FrameworkArtefacts::WithOwnValidatorsAndNativeDocs,
    consumes: NODE_SERVER_CONSUMES,
    framework_docs_off_fix: None,
    import_specifiers: None,
    base_paths: BasePathRouting::Shared,
    own_refusal_codes: &[],
};

fn fake_framework(own_validators: bool, native_docs: bool) -> NodeFramework {
    let mut framework = NodeFramework::thin(
        node_server_metadata(&FAKE_ROW),
        "fake",
        fake_framework_module,
    );

    if native_docs {
        framework.native_docs = Some(NativeDocsPlacement {
            docs_module: DOCS_MODULE,
            docs_source: fake_docs_source,
        });
    }

    if own_validators {
        framework.own_validators = Some(refusing_own_validators);
    }

    framework
}

#[test]
fn native_docs_files_write_the_guards_and_the_docs_module() -> TestResult {
    let ir = tasks_ir()?;
    let mut paths = serde_json::Map::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        paths.insert(
            format!("/{index}"),
            json!({ "get": { "operationId": operation.id.as_str() } }),
        );
    }

    let JsonValue::Object(members) =
        serde_json::from_value::<JsonValue>(json!({ "paths": paths }))?
    else {
        return Err("the document is no object".into());
    };
    let document = NativeDocsDocument {
        name: None,
        document: members,
    };
    let mut refusals = Vec::new();
    let files = native_docs_files(
        &ir,
        Some(&document),
        &fake_framework(false, true),
        &mut refusals,
    )?;
    let written: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();

    assert_eq!(refusals, vec![]);
    assert_eq!(
        written,
        ["native-docs/contract-document.ts", "fake-docs.ts"]
    );
    assert_eq!(
        files[1].contents,
        format!("// {} operations\n", ir.operations.len())
    );
    assert!(files[0].contents.contains("assertOpenApi31"));

    Ok(())
}

#[test]
fn native_docs_files_without_a_document_refuse_and_write_nothing() -> TestResult {
    let ir = tasks_ir()?;
    let mut refusals = Vec::new();
    let files = native_docs_files(&ir, None, &fake_framework(false, true), &mut refusals)?;

    assert_eq!(files, vec![]);
    assert_eq!(codes(&refusals), ["nativeDocs.document.missing"]);

    Ok(())
}

#[test]
fn a_framework_that_declares_native_docs_without_a_placement_is_an_internal_error() -> TestResult {
    let ir = tasks_ir()?;
    let failure = native_docs_files(&ir, None, &fake_framework(false, false), &mut Vec::new())
        .err()
        .ok_or("wrote files")?;

    assert!(matches!(failure, TargetFailure::Internal(_)));

    Ok(())
}

#[test]
fn own_validators_that_refuse_write_nothing_and_report_each_refusal_once() -> TestResult {
    let ir = tasks_ir()?;
    let outcome = write_own_validators(
        &ir,
        &fake_framework(true, false),
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Js,
    )?;

    let OwnValidatorsOutcome::Refused(refusals) = outcome else {
        return Err("the validators were written".into());
    };

    assert_eq!(codes(&refusals), ["a.refusal"]);

    Ok(())
}

#[test]
fn a_framework_with_no_own_validators_is_refused_without_a_reason() -> TestResult {
    let ir = tasks_ir()?;
    let outcome = write_own_validators(
        &ir,
        &fake_framework(false, false),
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Js,
    )?;

    assert_eq!(outcome, OwnValidatorsOutcome::Refused(Vec::new()));

    Ok(())
}

fn written_own_validators(
    _ir: &ContractIr,
    _refusals: &mut Vec<Refusal>,
    _options: ValidatorsOptions,
    _style: ImportSpecifierStyle,
) -> Result<Option<OwnValidators>, TargetFailure> {
    let ir =
        tasks_ir().map_err(|error| seampact_diagnostics::InternalError::new(error.to_string()))?;
    let descriptor = validators_descriptor(&ir, "standard-schema")
        .map_err(|error| seampact_diagnostics::InternalError::new(error.to_string()))?;

    Ok(Some(OwnValidators {
        files: vec![seampact_target::GeneratedFile {
            path: "schemas.ts".to_owned(),
            contents: "export {};\n".to_owned(),
        }],
        descriptor,
    }))
}

#[test]
fn written_own_validators_sit_under_the_validators_directory_with_a_relative_link() -> TestResult {
    let ir = tasks_ir()?;
    let mut framework = fake_framework(true, false);

    framework.own_validators = Some(written_own_validators);

    let OwnValidatorsOutcome::Written(written) = write_own_validators(
        &ir,
        &framework,
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Js,
    )?
    else {
        return Err("the validators were refused".into());
    };

    assert_eq!(written.files[0].path, "validators/schemas.ts");
    assert_eq!(
        written.link.location,
        LinkLocation::Relative {
            path: "validators".to_owned()
        }
    );

    Ok(())
}

const FASTIFY_ROW: FrameworkRow = FrameworkRow {
    package: "@seampact/codegen-fastify",
    ..FAKE_ROW
};

#[test]
fn the_own_validators_library_is_the_one_the_compatibility_data_records() -> TestResult {
    let matrix = CompatibilityMatrix::parse()?;
    let mut framework = NodeFramework::thin(
        node_server_metadata(&FASTIFY_ROW),
        "fastify",
        fake_framework_module,
    );

    assert_eq!(own_validators_library(&framework, &matrix)?, None);

    framework.own_validators = Some(refusing_own_validators);

    assert_eq!(
        own_validators_library(&framework, &matrix)?,
        Some("ajv".to_owned())
    );

    // The record of `@seampact/codegen-hono` lists no validators of its own.
    let mut hono = HONO_FRAMEWORK;

    hono.own_validators = Some(refusing_own_validators);

    assert!(own_validators_library(&hono, &matrix).is_err());

    Ok(())
}
