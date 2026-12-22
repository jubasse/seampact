//! The Fastify target's refusals and its own Ajv validators, on the reference contract.

use seampact_family_node_server::{FrameworkModuleInput, NodeServerOptions};
use seampact_family_validators::ValidatorsOptions;
use seampact_gen_fastify::FASTIFY_FRAMEWORK;
use seampact_ir::ContractIr;
use seampact_target::{ImportSpecifierStyle, Refusal};
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir, reference_ir_with,
};
use serde_json::json;

const REFERENCE_API: &str = "tasks";

fn module_refusals(ir: &ContractIr) -> TestResult<Vec<Refusal>> {
    let mut refusals = Vec::new();
    let options = NodeServerOptions::default();

    (FASTIFY_FRAMEWORK.framework_source)(
        &FrameworkModuleInput {
            ir,
            options: &options,
            import_specifiers: ImportSpecifierStyle::Js,
            docs_module: None,
        },
        &mut refusals,
    )?;

    Ok(refusals)
}

#[test]
fn a_segment_that_mixes_a_placeholder_with_text_is_refused_and_a_literal_one_is_not() -> TestResult
{
    let mixed = reference_ir_with(REFERENCE_API, |document| {
        let index = operation_index(document, "getTask")?;

        json_at_mut(document, &format!("/operations/{index}"))?["path"] =
            json!("/tasks/{id}:archive");

        Ok(())
    })?;
    let literal = reference_ir_with(REFERENCE_API, |document| {
        let index = operation_index(document, "getTask")?;

        json_at_mut(document, &format!("/operations/{index}"))?["path"] = json!("/tasks/:batch");

        Ok(())
    })?;
    let codes = |refusals: &[Refusal]| -> Vec<String> {
        refusals
            .iter()
            .map(|refusal| refusal.code.clone())
            .collect()
    };

    assert_eq!(
        codes(&module_refusals(&mixed)?),
        ["path.segment.mixed.unsupported"]
    );
    assert_eq!(codes(&module_refusals(&literal)?), Vec::<String>::new());

    Ok(())
}

#[test]
fn the_own_validators_are_the_schemas_the_support_module_and_the_index() -> TestResult {
    let own_validators = FASTIFY_FRAMEWORK
        .own_validators
        .ok_or("the Fastify framework writes no validators")?;
    let mut refusals = Vec::new();
    let own = own_validators(
        &reference_ir(REFERENCE_API)?,
        &mut refusals,
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Js,
    )?
    .ok_or("no validators")?;
    let paths: Vec<&str> = own.files.iter().map(|file| file.path.as_str()).collect();

    assert_eq!(refusals, vec![]);
    assert_eq!(
        paths,
        [
            "schemas/input.ts",
            "schemas/output.ts",
            "operations/input.ts",
            "ajv-support.ts",
            "wire-checks.ts",
            "index.ts",
        ]
    );
    assert!(
        own.files
            .iter()
            .find(|file| file.path == "operations/input.ts")
            .is_some_and(|file| file
                .contents
                .contains(r#"ajvStandardSchema({"type":"object","properties":{"#))
    );

    Ok(())
}

#[test]
fn a_wire_name_that_would_set_the_prototype_is_refused_instead_of_written_unchecked() -> TestResult
{
    let ir = reference_ir_with(REFERENCE_API, |document| {
        *json_at_mut(document, "/schemas/Task/properties/1/name")? = json!("__proto__");

        Ok(())
    })?;
    let own_validators = FASTIFY_FRAMEWORK
        .own_validators
        .ok_or("the Fastify framework writes no validators")?;
    let mut refusals = Vec::new();
    let outcome = own_validators(
        &ir,
        &mut refusals,
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Js,
    );
    let refused_codes: Vec<&str> = match &outcome {
        Err(seampact_target::TargetFailure::Refused(refused)) => refused
            .0
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect(),
        _ => refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect(),
    };

    assert!(
        refused_codes.contains(&"wire.name.proto.unsupported"),
        "{refused_codes:?}"
    );

    Ok(())
}

#[test]
fn the_module_and_the_validators_are_extensionless_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir(REFERENCE_API)?;
    let options = NodeServerOptions::default();
    let mut refusals = Vec::new();
    let module = (FASTIFY_FRAMEWORK.framework_source)(
        &FrameworkModuleInput {
            ir: &ir,
            options: &options,
            import_specifiers: ImportSpecifierStyle::Extensionless,
            docs_module: None,
        },
        &mut refusals,
    )?;
    let own_validators = FASTIFY_FRAMEWORK
        .own_validators
        .ok_or("the Fastify framework writes no validators")?;
    let own = own_validators(
        &ir,
        &mut refusals,
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Extensionless,
    )?
    .ok_or("no validators were written")?;

    assert!(!module.contains(".js\""));

    for file in &own.files {
        let relative = file.contents.replace("\"ajv/dist/2020.js\"", "");

        assert!(!relative.contains(".js\""), "{}", file.path);
    }

    Ok(())
}
