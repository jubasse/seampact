//! The client options: what `errorStyle` accepts and how the other forms are refused.

use seampact_family_fetch_client::{FetchClientOptions, parse_fetch_client_options};
use seampact_json::JsonValue;
use seampact_target::{ClientErrorStyle, Refusal};
use seampact_target_testing::TestResult;

fn options(text: &str) -> TestResult<JsonValue> {
    let value: serde_json::Value = serde_json::from_str(text)?;

    Ok(JsonValue::try_from(value)?)
}

fn refusals_of(text: &str) -> TestResult<Vec<Refusal>> {
    match parse_fetch_client_options(Some(&options(text)?)) {
        Ok(parsed) => Err(format!("the options were read as {parsed:?}").into()),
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
fn absent_and_empty_options_take_the_result_style() -> TestResult {
    let expected = FetchClientOptions {
        error_style: ClientErrorStyle::Result,
    };

    assert_eq!(
        parse_fetch_client_options(None).map_err(|refused| refused.to_string())?,
        expected
    );
    assert_eq!(
        parse_fetch_client_options(Some(&options("{}")?)).map_err(|refused| refused.to_string())?,
        expected
    );

    Ok(())
}

#[test]
fn reads_each_error_style() -> TestResult {
    for (text, style) in [
        (r#"{"errorStyle": "result"}"#, ClientErrorStyle::Result),
        (r#"{"errorStyle": "throw"}"#, ClientErrorStyle::Throw),
    ] {
        assert_eq!(
            parse_fetch_client_options(Some(&options(text)?))
                .map_err(|refused| refused.to_string())?
                .error_style,
            style
        );
    }

    Ok(())
}

#[test]
fn options_that_are_no_object_are_refused_at_the_root() -> TestResult {
    for text in ["[1]", "null", "3", "\"throw\""] {
        let refusals = refusals_of(text)?;

        assert_eq!(
            codes_and_members(&refusals),
            [("options.invalid", Some(""))],
            "{text}"
        );
        assert_eq!(refusals[0].message, "The target options are not an object.");
    }

    Ok(())
}

#[test]
fn an_unknown_key_is_refused_at_its_escaped_pointer_in_javascript_key_order() -> TestResult {
    let refusals = refusals_of(r#"{"x": 1, "errorStyle": "throw", "a/b": 2, "10": 3, "9": 4}"#)?;

    assert_eq!(
        codes_and_members(&refusals),
        [
            ("options.unknown", Some("/9")),
            ("options.unknown", Some("/10")),
            ("options.unknown", Some("/x")),
            ("options.unknown", Some("/a~1b")),
        ]
    );
    assert_eq!(
        refusals[2].message,
        "The option 'x' is not one this target knows; it takes 'errorStyle' only."
    );
    assert_eq!(refusals[2].fix, "Remove 'x' from the target's `options`.");

    Ok(())
}

#[test]
fn an_error_style_that_is_not_a_style_is_refused_with_its_json_text() -> TestResult {
    for (written, shown) in [
        (r#""loud""#, r#""loud""#),
        ("3", "3"),
        ("null", "null"),
        (r#"{"a": [1]}"#, r#"{"a":[1]}"#),
        (r#""a\"b""#, r#""a\"b""#),
    ] {
        let refusals = refusals_of(&format!(r#"{{"errorStyle": {written}}}"#))?;

        assert_eq!(
            codes_and_members(&refusals),
            [("options.errorStyle.invalid", Some("/errorStyle"))],
            "{written}"
        );
        assert_eq!(
            refusals[0].message,
            format!("The option 'errorStyle' is {shown}, not one of result, throw.")
        );
    }

    Ok(())
}

#[test]
fn an_invalid_error_style_comes_after_the_unknown_keys() -> TestResult {
    let refusals = refusals_of(r#"{"errorStyle": 1, "extra": true}"#)?;

    assert_eq!(
        codes_and_members(&refusals),
        [
            ("options.unknown", Some("/extra")),
            ("options.errorStyle.invalid", Some("/errorStyle")),
        ]
    );

    Ok(())
}
