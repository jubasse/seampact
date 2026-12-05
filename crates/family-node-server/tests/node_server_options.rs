//! The options parser of every Node server target: defaults, each refusal and its order.

use seampact_family_node_server::{
    AcceptedNodeServerOptions, NodeServerOptions, parse_node_server_options,
};
use seampact_family_validators::RulesMode;
use seampact_js::FiniteNumber;
use seampact_json::JsonValue;
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode, ResponsesMode};
use seampact_target::Refusal;
use seampact_target_testing::TestResult;
use serde_json::json;

const THIN: AcceptedNodeServerOptions = AcceptedNodeServerOptions {
    compression: false,
    rules: false,
    target_keys: &[],
};

const FULL: AcceptedNodeServerOptions = AcceptedNodeServerOptions {
    compression: true,
    rules: true,
    target_keys: &["docs"],
};

fn options(raw: serde_json::Value) -> TestResult<JsonValue> {
    Ok(serde_json::from_value(raw)?)
}

fn refusals_of(
    raw: serde_json::Value,
    accepted: &AcceptedNodeServerOptions,
) -> TestResult<Vec<Refusal>> {
    match parse_node_server_options(Some(&options(raw)?), accepted) {
        Ok(parsed) => Err(format!("parsed {parsed:?}").into()),
        Err(refused) => Ok(refused.0),
    }
}

fn codes_and_members(refusals: &[Refusal]) -> Vec<(&str, Option<&str>)> {
    refusals
        .iter()
        .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
        .collect()
}

#[test]
fn absent_and_empty_options_read_as_the_defaults() -> TestResult {
    let defaults = NodeServerOptions {
        responses: ResponsesMode::Strict,
        body_validation: false,
        framework_etag: FrameworkEtagMode::Strip,
        catch_all: true,
        compression: CompressionOption::Threshold {
            threshold_bytes: FiniteNumber::from_i64(1024),
        },
        rules: None,
    };

    assert_eq!(parse_node_server_options(None, &THIN)?, defaults);
    assert_eq!(
        parse_node_server_options(Some(&options(json!({}))?), &THIN)?,
        defaults
    );

    Ok(())
}

#[test]
fn reads_every_option_a_framework_accepts() -> TestResult {
    let parsed = parse_node_server_options(
        Some(&options(json!({
            "responses": "warn",
            "bodyValidation": true,
            "frameworkEtag": "keep",
            "catchAll": false,
            "compression": { "thresholdBytes": 2048 },
            "rules": "seampact-consistent",
        }))?),
        &FULL,
    )?;

    assert_eq!(parsed.responses, ResponsesMode::Warn);
    assert!(parsed.body_validation);
    assert_eq!(parsed.framework_etag, FrameworkEtagMode::Keep);
    assert!(!parsed.catch_all);
    assert_eq!(
        parsed.compression,
        CompressionOption::Threshold {
            threshold_bytes: FiniteNumber::from_i64(2048)
        }
    );
    assert_eq!(parsed.rules, Some(RulesMode::SeampactConsistent));

    Ok(())
}

#[test]
fn a_threshold_beyond_2_pow_53_is_read_as_the_double_it_is() -> TestResult {
    for bytes in [json!(1e21), json!(1_152_921_504_606_846_976_u64)] {
        let parsed = parse_node_server_options(
            Some(&options(
                json!({ "compression": { "thresholdBytes": bytes } }),
            )?),
            &FULL,
        );

        assert!(parsed.is_ok(), "{bytes}: {parsed:?}");
    }

    Ok(())
}

#[test]
fn options_that_are_no_object_are_refused_at_the_root() -> TestResult {
    for raw in [json!([1]), json!(null), json!("strict"), json!(3)] {
        let refusals = refusals_of(raw.clone(), &THIN)?;

        assert_eq!(
            codes_and_members(&refusals),
            [("options.invalid", Some(""))],
            "{raw}"
        );
        assert_eq!(refusals[0].message, "The target options are not an object.");
    }

    Ok(())
}

#[test]
fn an_unknown_key_lists_what_the_target_takes_in_js_key_order() -> TestResult {
    let refusals = refusals_of(json!({ "b/c": 1, "10": 2, "9": 3, "a": 4 }), &FULL)?;

    assert_eq!(
        codes_and_members(&refusals),
        [
            ("options.unknown", Some("/9")),
            ("options.unknown", Some("/10")),
            ("options.unknown", Some("/b~1c")),
            ("options.unknown", Some("/a")),
        ]
    );
    assert_eq!(
        refusals[0].message,
        "The option '9' is not one this target knows; it takes 'responses', 'bodyValidation', 'frameworkEtag', 'catchAll', 'compression', 'rules', 'docs'."
    );
    assert_eq!(refusals[0].fix, "Remove '9' from the target's `options`.");

    Ok(())
}

#[test]
fn compression_and_rules_are_unknown_to_a_framework_that_does_not_take_them() -> TestResult {
    let refusals = refusals_of(
        json!({ "compression": "off", "rules": "native", "docs": true }),
        &THIN,
    )?;

    assert_eq!(
        codes_and_members(&refusals),
        [
            ("options.unknown", Some("/compression")),
            ("options.unknown", Some("/rules")),
            ("options.unknown", Some("/docs")),
        ]
    );
    assert!(
        refusals[0]
            .message
            .ends_with("it takes 'responses', 'bodyValidation', 'frameworkEtag', 'catchAll'.")
    );

    Ok(())
}

#[test]
fn each_invalid_value_is_refused_at_its_member_naming_the_value_written() -> TestResult {
    let refusals = refusals_of(
        json!({
            "responses": "loose",
            "bodyValidation": "yes",
            "frameworkEtag": ["keep"],
            "catchAll": null,
            "compression": { "thresholdBytes": 1.5 },
        }),
        &FULL,
    )?;

    assert_eq!(
        codes_and_members(&refusals),
        [
            ("options.responses.invalid", Some("/responses")),
            ("options.bodyValidation.invalid", Some("/bodyValidation")),
            ("options.frameworkEtag.invalid", Some("/frameworkEtag")),
            ("options.catchAll.invalid", Some("/catchAll")),
            ("options.compression.invalid", Some("/compression")),
        ]
    );
    assert_eq!(
        refusals[0].message,
        "The option 'responses' is \"loose\", not one of strict, warn."
    );
    assert_eq!(
        refusals[1].message,
        "The option 'bodyValidation' is \"yes\", not true or false."
    );
    assert_eq!(
        refusals[2].message,
        "The option 'frameworkEtag' is [\"keep\"], not one of strip, keep."
    );
    assert_eq!(
        refusals[3].message,
        "The option 'catchAll' is null, not true or false."
    );
    assert_eq!(
        refusals[4].message,
        "The option 'compression' is {\"thresholdBytes\":1.5}, not 'off' or { thresholdBytes: <whole number> }."
    );

    Ok(())
}

#[test]
fn a_compression_threshold_is_a_whole_number_of_bytes_from_zero() -> TestResult {
    for threshold in [json!(0), json!(1024.0), json!(9_007_199_254_740_991_i64)] {
        let parsed = parse_node_server_options(
            Some(&options(
                json!({ "compression": { "thresholdBytes": threshold } }),
            )?),
            &FULL,
        )?;

        assert!(
            matches!(parsed.compression, CompressionOption::Threshold { .. }),
            "{threshold}"
        );
    }

    for refused in [
        json!({ "thresholdBytes": -1 }),
        json!({ "thresholdBytes": 1.5 }),
        json!({ "thresholdBytes": -1e21 }),
        json!({ "thresholdBytes": "1" }),
        json!({ "thresholdBytes": 1, "level": 2 }),
        json!("on"),
    ] {
        let refusals = refusals_of(json!({ "compression": refused }), &FULL)?;

        assert_eq!(
            codes_and_members(&refusals),
            [("options.compression.invalid", Some("/compression"))],
            "{refused}"
        );
    }

    Ok(())
}

#[test]
fn an_invalid_rules_value_adds_the_validators_refusal_after_the_others() -> TestResult {
    let refusals = refusals_of(json!({ "rules": "loose", "responses": 1 }), &FULL)?;

    assert_eq!(
        codes_and_members(&refusals),
        [
            ("options.responses.invalid", Some("/responses")),
            ("options.rules.invalid", Some("/rules")),
        ]
    );

    Ok(())
}
