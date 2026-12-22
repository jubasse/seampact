//! The `nestjs` target answers its own option `reply` before it hands the entry to the Node
//! server target of the reply mode.

use seampact_family_node_server::{FrameworkModuleInput, NodeServerOptions};
use seampact_gen_nestjs::{NESTJS, NESTJS_HANDLER_FRAMEWORK, NESTJS_INTERCEPTOR_FRAMEWORK};
use seampact_json::JsonValue;
use seampact_target::{GenerateRequest, Generator, ImportSpecifierStyle, TargetFailure};
use seampact_target_testing::{TestResult, json_at_mut, operation_index, reference_ir_with};
use serde_json::json;

fn refusal_codes(failure: TargetFailure) -> TestResult<Vec<String>> {
    match failure {
        TargetFailure::Refused(refused) => {
            Ok(refused.0.into_iter().map(|refusal| refusal.code).collect())
        }
        TargetFailure::Internal(error) => Err(error.to_string().into()),
    }
}

#[test]
fn the_target_is_the_nestjs_target_of_the_handler_reply_mode() {
    assert_eq!(Generator::metadata(&NESTJS).id.as_str(), "nestjs");
    assert_eq!(
        Generator::metadata(&NESTJS).refusal_codes.own,
        Some(seampact_gen_nestjs::refusal_code::ALL)
    );
}

#[test]
fn an_invalid_reply_is_refused_before_anything_else() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let options = JsonValue::try_from(json!({ "reply": "both" }))?;
    let request = GenerateRequest::new(&ir).with_options(Some(&options));
    let Err(failure) = NESTJS.generate(&request) else {
        return Err("an invalid reply was accepted".into());
    };

    assert_eq!(refusal_codes(failure)?, ["options.reply.invalid"]);

    Ok(())
}

#[test]
fn describe_reads_the_reply_option_too() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let options = JsonValue::try_from(json!({ "reply": 7 }))?;
    let Err(failure) = NESTJS.describe(&ir, &options) else {
        return Err("an invalid reply was accepted".into());
    };

    assert_eq!(refusal_codes(failure)?, ["options.reply.invalid"]);

    Ok(())
}

const HOSTILE_OPERATION_ID: &str = "getTask*/ alert(1); /*";

#[test]
fn an_operation_id_with_a_comment_end_cannot_close_a_decorator_comment() -> TestResult {
    let ir = reference_ir_with("tasks", |document| {
        let index = operation_index(document, "getTask")?;

        *json_at_mut(document, &format!("/operations/{index}/id"))? = json!(HOSTILE_OPERATION_ID);

        Ok(())
    })?;
    let options = NodeServerOptions::default();

    for framework in [&NESTJS_HANDLER_FRAMEWORK, &NESTJS_INTERCEPTOR_FRAMEWORK] {
        let mut refusals = Vec::new();
        let source = (framework.framework_source)(
            &FrameworkModuleInput {
                ir: &ir,
                options: &options,
                import_specifiers: ImportSpecifierStyle::Js,
                docs_module: None,
            },
            &mut refusals,
        )
        .map_err(|failure| failure.to_string())?;

        for line in source.lines().filter(|line| line.starts_with("/**")) {
            assert!(
                line.matches("*/").count() == 1 && line.ends_with("*/"),
                "{line}"
            );
        }
    }

    Ok(())
}

#[test]
fn the_module_imports_its_siblings_without_extension_when_the_entry_asks_for_it() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;
    let options = NodeServerOptions::default();
    let mut refusals = Vec::new();
    let source = (NESTJS_HANDLER_FRAMEWORK.framework_source)(
        &FrameworkModuleInput {
            ir: &ir,
            options: &options,
            import_specifiers: ImportSpecifierStyle::Extensionless,
            docs_module: Some("nestjs-docs"),
        },
        &mut refusals,
    )
    .map_err(|failure| failure.to_string())?;

    assert!(source.contains("from \"./nestjs-docs\";"));
    assert!(!source.contains(".js\""));

    Ok(())
}
