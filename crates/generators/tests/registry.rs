//! The checks the TypeScript ran at load or by its types, over every generator of the registry.

use seampact_gen_probe::PROBES;
use seampact_generators::registry;
use seampact_ir::{ContractIr, Feature, RELATIONSHIPS_FEATURE};
use seampact_json::JsonValue;
use seampact_target::{
    FIRST_PARTY_TARGETS, GenerateRequest, Registry, TargetFailure, artefact_declaration_problems,
};

/// The generator that serves the relationships feature; every other one refuses it.
const LARAVEL_TARGET_ID: &str = "laravel";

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
