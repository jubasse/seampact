//! The checks the TypeScript ran at load or by its types, over every generator of the registry.

use seampact_gen_probe::PROBES;
use seampact_generators::registry;
use seampact_ir::{ContractIr, Feature, RELATIONSHIPS_FEATURE};
use seampact_json::JsonValue;
use seampact_target::{
    FIRST_PARTY_TARGETS, GenerateRequest, Generator, Refusal, Registry, TargetFailure,
    artefact_declaration_problems,
};
use seampact_target_testing::{
    TestResult, add_object, add_schema, json_at_mut, operation_mut, property, reference,
    reference_ir, reference_ir_with, refusals_of, text,
};
use serde_json::{Value, json};

/// The generator that serves the relationships feature; every other one refuses it.
const LARAVEL_TARGET_ID: &str = "laravel";

/// The servers whose release lists name the forms they do not write yet.
const PHP_AND_SPRING_SERVERS: [&str; 4] =
    ["laravel", "symfony", "api-platform", SPRING_BOOT_TARGET_ID];

const SPRING_BOOT_TARGET_ID: &str = "spring-boot";

/// The first-party generators and the probes, so the checks run before the first family lands.
fn every_generator() -> Registry {
    registry().with(&PROBES)
}

#[test]
fn every_generator_declares_valid_artefacts() {
    for generator in every_generator().generators() {
        let metadata = generator.metadata();

        assert_eq!(
            artefact_declaration_problems(metadata.artefacts),
            Vec::<String>::new(),
            "generator {}",
            metadata.id
        );
    }
}

#[test]
fn every_registered_id_is_a_first_party_short_id_or_a_probe_s() {
    for generator in every_generator().generators() {
        let id = generator.metadata().id;
        let is_first_party = FIRST_PARTY_TARGETS.iter().any(|target| target.id == id);
        let is_probe = PROBES.iter().any(|probe| probe.metadata().id == id);

        assert!(is_first_party || is_probe, "generator {id}");
    }
}

#[test]
fn every_first_party_provider_describes_each_kind_it_provides() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/expected/reference/ir/tasks.json"
    ))
    .unwrap();
    let ir = ContractIr::from_json_text(&text).unwrap();
    let no_options = JsonValue::Object(seampact_json::JsonObject::new());

    // The probes describe what their options say, so only the first-party providers are held to
    // describing every provided kind with no options.
    for generator in registry().generators() {
        let metadata = generator.metadata();
        let descriptors = generator.describe(&ir, &no_options).unwrap();

        for kind in metadata.provides.kinds() {
            assert!(
                descriptors.of(kind).is_some(),
                "generator {} provides {} but does not describe it",
                metadata.id,
                kind.as_str()
            );
        }
    }
}

#[test]
fn the_build_registry_resolves_no_probe() {
    for probe in PROBES {
        let probe_id = probe.metadata().id.as_str();

        assert!(
            registry().lookup(probe_id).is_err(),
            "the build registry resolves the probe {probe_id}"
        );
    }
}

#[test]
fn every_generator_but_laravel_refuses_the_relationships_feature_by_name() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/expected/reference/ir/tasks.json"
    ))
    .unwrap();
    let mut ir = ContractIr::from_json_text(&text).unwrap();
    let feature = Feature::from_static(RELATIONSHIPS_FEATURE);

    ir.features.push(feature.clone());

    for operation in &mut ir.operations {
        operation.features.push(feature.clone());
    }

    for generator in registry().generators() {
        let id = generator.metadata().id;

        if id.as_str() == LARAVEL_TARGET_ID {
            continue;
        }

        let refusals = match generator.generate(&GenerateRequest::new(&ir)) {
            Err(TargetFailure::Refused(refused)) => refused.0,
            Err(TargetFailure::Internal(error)) => panic!("generator {id}: {error}"),
            Ok(_) => panic!("generator {id} generated an IR with the relationships feature"),
        };

        assert!(
            refusals
                .iter()
                .any(|refusal| refusal.code == "ir.feature.unsupported"
                    && refusal.message.contains("'relationships'")),
            "generator {id}: {refusals:?}"
        );
    }
}

/// The refusals `generator` answers `request` with.
fn refusals_of_request(
    generator: &dyn Generator,
    request: &GenerateRequest<'_>,
) -> TestResult<Vec<Refusal>> {
    let id = generator.metadata().id;

    match generator.generate(request) {
        Err(failure) => refusals_of(failure),
        Ok(_) => Err(format!("generator {id} generated an IR it must refuse").into()),
    }
}

#[test]
fn every_generator_refuses_a_newer_ir_version_and_revision() -> TestResult {
    let mut newer_version = reference_ir("tasks")?;
    let mut newer_revision = reference_ir("tasks")?;

    newer_version.ir_version += 1;
    newer_revision.ir_revision += 1;

    for (ir, code) in [
        (&newer_version, "ir.version.unsupported"),
        (&newer_revision, "ir.revision.mismatch"),
    ] {
        for generator in registry().generators() {
            let refusals = refusals_of_request(generator, &GenerateRequest::new(ir))?;
            let id = generator.metadata().id;

            assert!(
                refusals.iter().any(|refusal| refusal.code == code),
                "generator {id}: {refusals:?}"
            );
        }
    }

    Ok(())
}

/// Makes `getTask` answer a union of two objects.
fn answer_a_union(document: &mut Value) -> TestResult {
    let required = json!({});

    add_object(
        document,
        "NoticeEmpty",
        &["notice", "empty"],
        &[property("label", &text(), &required)],
    )?;
    add_object(
        document,
        "NoticeMoved",
        &["notice", "moved"],
        &[property("folder", &text(), &required)],
    )?;
    add_schema(
        document,
        "Notice",
        &["notice"],
        &json!({
            "kind": "union",
            "tag": { "in": "body", "property": "kind" },
            "variants": [
                { "tag": "empty", "schema": "NoticeEmpty" },
                { "tag": "moved", "schema": "NoticeMoved" },
            ],
        }),
    )?;
    let get_task = operation_mut(document, "getTask")?;

    *json_at_mut(get_task, "/responses/0/body")? = reference("Notice");

    Ok(())
}

fn answer_the_shape(document: &mut Value, shape: &str) -> TestResult {
    let get_task = operation_mut(document, "getTask")?;

    *json_at_mut(get_task, "/responses/0/shape")? = json!(shape);

    Ok(())
}

#[test]
fn the_php_and_spring_servers_refuse_a_union_a_binary_and_a_redirect() -> TestResult {
    // Each form's refusal code and a word of its message: both responses share one code.
    let forms = [
        (
            "schema.union.unsupported",
            "union",
            reference_ir_with("tasks", answer_a_union)?,
        ),
        (
            "response.shape.unsupported",
            "'binary'",
            reference_ir_with("tasks", |document| answer_the_shape(document, "binary"))?,
        ),
        (
            "response.shape.unsupported",
            "'redirect'",
            reference_ir_with("tasks", |document| answer_the_shape(document, "redirect"))?,
        ),
    ];

    let spring_options = JsonValue::object([("package", JsonValue::text("com.example.api"))]);

    for (code, word, ir) in &forms {
        for target in PHP_AND_SPRING_SERVERS {
            let generator = registry()
                .lookup(target)
                .map_err(|problem| format!("{target}: {problem:?}"))?;
            // Spring Boot has no default package and refuses before reading the contract.
            let options = (target == SPRING_BOOT_TARGET_ID).then_some(&spring_options);
            let refusals =
                refusals_of_request(generator, &GenerateRequest::new(ir).with_options(options))?;

            assert!(
                refusals
                    .iter()
                    .any(|refusal| &refusal.code == code && refusal.message.contains(word)),
                "{target} did not refuse the {word} with {code}: {refusals:?}"
            );
        }
    }

    Ok(())
}
