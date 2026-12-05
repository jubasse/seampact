//! The readers of one raw Node server option value.

use seampact_family_node_server::{
    NodeServerOptions, compression_option_of, framework_etag_mode_of, option_value,
    response_settings_of, responses_mode_of,
};
use seampact_js::FiniteNumber;
use seampact_json::JsonValue;
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode, ResponsesMode};
use seampact_target_testing::TestResult;
use serde_json::json;

fn value(raw: serde_json::Value) -> TestResult<JsonValue> {
    Ok(serde_json::from_value(raw)?)
}

fn threshold(bytes: &serde_json::Value) -> TestResult<Option<CompressionOption>> {
    Ok(compression_option_of(&value(
        json!({ "thresholdBytes": bytes }),
    )?))
}

fn threshold_of(threshold_bytes: f64) -> CompressionOption {
    CompressionOption::Threshold {
        threshold_bytes: FiniteNumber::new(threshold_bytes)
            .unwrap_or_else(|| FiniteNumber::from_i64(0)),
    }
}

#[test]
fn reads_a_mode_only_from_its_exact_text() -> TestResult {
    assert_eq!(
        responses_mode_of(&value(json!("warn"))?),
        Some(ResponsesMode::Warn)
    );
    assert_eq!(responses_mode_of(&value(json!("Strict"))?), None);
    assert_eq!(responses_mode_of(&value(json!(true))?), None);
    assert_eq!(
        framework_etag_mode_of(&value(json!("keep"))?),
        Some(FrameworkEtagMode::Keep)
    );
    assert_eq!(framework_etag_mode_of(&value(json!("warn"))?), None);

    Ok(())
}

#[test]
fn reads_compression_off_or_a_whole_threshold() -> TestResult {
    assert_eq!(
        compression_option_of(&value(json!("off"))?),
        Some(CompressionOption::Off)
    );
    assert_eq!(threshold(&json!(2048))?, Some(threshold_of(2048.0)));
    assert_eq!(threshold(&json!(2048.0))?, Some(threshold_of(2048.0)));
    assert_eq!(threshold(&json!(0))?, Some(threshold_of(0.0)));
    assert_eq!(threshold(&json!(1e21))?, Some(threshold_of(1e21)));
    assert_eq!(threshold(&json!(-1))?, None);
    assert_eq!(threshold(&json!(1.5))?, None);
    assert_eq!(threshold(&json!("2048"))?, None);
    assert_eq!(compression_option_of(&value(json!("on"))?), None);
    assert_eq!(compression_option_of(&value(json!([]))?), None);
    assert_eq!(compression_option_of(&value(json!(null))?), None);
    assert_eq!(compression_option_of(&value(json!({}))?), None);
    assert_eq!(
        compression_option_of(&value(json!({ "thresholdBytes": 1, "other": 2 }))?),
        None
    );

    Ok(())
}

#[test]
fn takes_the_fallback_for_a_member_the_options_leave_out() -> TestResult {
    let raw = value(json!({ "responses": "warn", "bodyValidation": null }))?;
    let fallback = value(json!("strict"))?;
    let JsonValue::Object(members) = &raw else {
        return Err("the raw options are no object".into());
    };

    assert_eq!(
        option_value(members, "responses", &fallback),
        &value(json!("warn"))?
    );
    assert_eq!(
        option_value(members, "bodyValidation", &fallback),
        &JsonValue::Null
    );
    assert_eq!(option_value(members, "catchAll", &fallback), &fallback);

    Ok(())
}

#[test]
fn the_settings_the_registration_may_override_are_two_of_the_options() {
    let options = NodeServerOptions {
        responses: ResponsesMode::Warn,
        body_validation: true,
        framework_etag: FrameworkEtagMode::Keep,
        catch_all: false,
        compression: CompressionOption::Off,
        rules: None,
    };

    let settings = response_settings_of(&options);

    assert_eq!(settings.responses, ResponsesMode::Warn);
    assert!(settings.body_validation);
}
