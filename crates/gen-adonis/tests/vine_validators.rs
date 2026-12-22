//! The `VineJS` validators the target writes when the entry gives no `validators` link, on the
//! reference contract.

use seampact_family_node_server::OwnValidators;
use seampact_family_node_server::{FrameworkModuleInput, NodeServerOptions};
use seampact_family_validators::{RulesMode, ValidatorsOptions};
use seampact_gen_adonis::ADONIS_FRAMEWORK;
use seampact_ir::ContractIr;
use seampact_target::{ImportSpecifierStyle, Refusal};
use seampact_target_testing::{
    TestResult, json_at_mut, operation_index, reference_ir, reference_ir_with,
};
use serde_json::json;

const REFERENCE_API: &str = "tasks";

fn written(ir: &ContractIr, rules: RulesMode) -> TestResult<(Option<OwnValidators>, Vec<Refusal>)> {
    let own_validators = ADONIS_FRAMEWORK
        .own_validators
        .ok_or("the AdonisJS framework writes no validators")?;
    let mut refusals = Vec::new();
    let own = own_validators(
        ir,
        &mut refusals,
        ValidatorsOptions { rules },
        ImportSpecifierStyle::Js,
    )?;

    Ok((own, refusals))
}

fn file_text(own: &OwnValidators, path: &str) -> TestResult<String> {
    own.files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.contents.clone())
        .ok_or_else(|| format!("no file {path}").into())
}

#[test]
fn writes_each_module_the_support_module_the_wire_checks_and_the_index() -> TestResult {
    let (own, refusals) = written(&reference_ir(REFERENCE_API)?, RulesMode::Native)?;
    let own = own.ok_or("no validators")?;
    let paths: Vec<&str> = own.files.iter().map(|file| file.path.as_str()).collect();

    assert_eq!(refusals, vec![]);
    assert_eq!(
        paths,
        [
            "schemas/input.ts",
            "schemas/output.ts",
            "operations/input.ts",
            "vine-support.ts",
            "wire-checks.ts",
            "index.ts",
        ]
    );
    assert!(file_text(&own, "vine-support.ts")?.contains("vineStandardSchema"));

    Ok(())
}

#[test]
fn native_marks_a_check_vine_has_a_rule_for_and_the_contract_checks_do_not() -> TestResult {
    let ir = reference_ir(REFERENCE_API)?;
    let (native, _) = written(&ir, RulesMode::Native)?;
    let (consistent, _) = written(&ir, RulesMode::SeampactConsistent)?;
    let native_text = file_text(&native.ok_or("no validators")?, "schemas/input.ts")?;
    let consistent_text = file_text(&consistent.ok_or("no validators")?, "schemas/input.ts")?;

    assert!(native_text.contains(r#""native":true"#), "{native_text}");
    assert!(!consistent_text.contains(r#""native":true"#));
    assert!(consistent_text.contains(r#""rule":"minLength","limit":"#));

    Ok(())
}

#[test]
fn a_wire_name_vine_cannot_hold_is_refused_with_the_name() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |document| {
        let index = operation_index(document, "getTask")?;

        json_at_mut(document, &format!("/operations/{index}/params/query"))?
            .as_array_mut()
            .ok_or("no query params")?
            .push(json!({
                "name": "a.b",
                "type": { "kind": "scalar", "type": "string", "refinements": {} },
                "required": false
            }));

        Ok(())
    })?;
    let (own, refusals) = written(&ir, RulesMode::Native)?;

    assert!(own.is_none());
    assert_eq!(
        refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect::<Vec<_>>(),
        ["wire.name.vinePath.unsupported"]
    );
    assert!(
        refusals[0]
            .message
            .starts_with(r#"The wire name "a.b", which VineJS"#)
    );

    Ok(())
}

#[test]
fn the_module_and_the_validators_are_extensionless_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir(REFERENCE_API)?;
    let options = NodeServerOptions::default();
    let mut refusals = Vec::new();
    let module = (ADONIS_FRAMEWORK.framework_source)(
        &FrameworkModuleInput {
            ir: &ir,
            options: &options,
            import_specifiers: ImportSpecifierStyle::Extensionless,
            docs_module: None,
        },
        &mut refusals,
    )?;
    let own_validators = ADONIS_FRAMEWORK
        .own_validators
        .ok_or("the AdonisJS framework writes no validators")?;
    let own = own_validators(
        &ir,
        &mut refusals,
        ValidatorsOptions::default(),
        ImportSpecifierStyle::Extensionless,
    )?
    .ok_or("no validators were written")?;

    assert!(!module.contains(".js\""));

    for file in &own.files {
        assert!(!file.contents.contains(".js\""), "{}", file.path);
    }

    Ok(())
}
