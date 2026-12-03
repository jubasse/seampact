//! The `nestjs` target answers its own option `reply` before it hands the entry to the Node
//! server target of the reply mode.

use seampact_gen_nestjs::NESTJS;
use seampact_json::JsonValue;
use seampact_target::{GenerateRequest, Generator, TargetFailure};
use seampact_target_testing::{TestResult, reference_ir_with};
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
