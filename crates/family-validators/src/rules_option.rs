//! The validators options: `rules`, the mode every validators target reads.

use seampact_js::js_key_order;
use seampact_json::{JsonValue, stringify_json};
use seampact_target::{IrLocation, Refusal, Refused, refusal_code as target_refusal_code};
use serde::Deserialize;

use crate::refusal_code;

/// The only option name.
const RULES_KEY: &str = "rules";

/// `native` renders the validator library's own rule wherever it has one, so the library
/// behaves as its users know it; `seampact-consistent` renders the generated checks, which give
/// the contract's verdict on every target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
pub enum RulesMode {
    /// The library's own rules; the default.
    #[default]
    #[serde(rename = "native")]
    Native,
    /// The generated checks.
    #[serde(rename = "seampact-consistent")]
    SeampactConsistent,
}

impl RulesMode {
    /// The mode as the option writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::SeampactConsistent => "seampact-consistent",
        }
    }
}

/// Every rules mode, in the order the refusal lists them.
pub const RULES_MODES: [RulesMode; 2] = [RulesMode::Native, RulesMode::SeampactConsistent];

/// The options of a validators target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValidatorsOptions {
    /// Whose rules the validators check by.
    #[serde(default)]
    pub rules: RulesMode,
}

/// Accepts `{}` and `rules: native | seampact-consistent`; any other key or value is refused by
/// name. Absent options read as `{}`.
///
/// # Errors
///
/// `options.invalid` for options that are not an object, `options.unknown` for each other key,
/// `options.rules.invalid` for a `rules` that is not a mode.
pub fn parse_validators_options(raw: Option<&JsonValue>) -> Result<ValidatorsOptions, Refused> {
    let absent = JsonValue::object([]);

    let JsonValue::Object(options) = raw.unwrap_or(&absent) else {
        return Err(Refused(vec![
            Refusal::new(
                target_refusal_code::OPTIONS_INVALID,
                "The target options are not an object.",
                "Write the target's `options` as an object, or leave it out.",
            )
            .with_member(""),
        ]));
    };

    let mut refusals: Vec<Refusal> = js_key_order(options.iter())
        .filter(|(key, _)| key.as_str() != RULES_KEY)
        .map(|(key, _)| refuse_unknown_option(key))
        .collect();

    let rules = match options.get(RULES_KEY) {
        None => Some(RulesMode::default()),
        Some(written) => rules_mode_of(written),
    };

    let Some(rules) = rules else {
        refusals.push(refuse_invalid_rules(options.get(RULES_KEY)));

        return Err(Refused(refusals));
    };

    if !refusals.is_empty() {
        return Err(Refused(refusals));
    }

    Ok(ValidatorsOptions { rules })
}

fn rules_mode_of(written: &JsonValue) -> Option<RulesMode> {
    let JsonValue::String(text) = written else {
        return None;
    };

    RULES_MODES.into_iter().find(|mode| mode.as_str() == text)
}

fn refuse_invalid_rules(written: Option<&JsonValue>) -> Refusal {
    let modes: Vec<&str> = RULES_MODES.iter().map(|mode| mode.as_str()).collect();
    let shown = written.map_or_else(|| "undefined".to_owned(), stringify_json);

    Refusal::new(
        refusal_code::OPTIONS_RULES_INVALID,
        format!(
            "The option '{RULES_KEY}' is {shown}, not one of {}.",
            modes.join(", ")
        ),
        "Set 'rules' to 'native' (the default) or 'seampact-consistent'.",
    )
    .with_member(format!("/{RULES_KEY}"))
}

fn refuse_unknown_option(key: &str) -> Refusal {
    Refusal::new(
        target_refusal_code::OPTIONS_UNKNOWN,
        format!("The option '{key}' is not one this target knows; it takes '{RULES_KEY}'."),
        format!("Remove '{key}' from the target's `options`."),
    )
    .with_member(IrLocation::root().below(&[key]).member)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(text: &str) -> JsonValue {
        let value: serde_json::Value = serde_json::from_str(text).unwrap();

        JsonValue::try_from(value).unwrap()
    }

    fn refusals_of(text: &str) -> Vec<Refusal> {
        parse_validators_options(Some(&options(text)))
            .unwrap_err()
            .0
    }

    fn codes_and_members(refusals: &[Refusal]) -> Vec<(&str, Option<&str>)> {
        refusals
            .iter()
            .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
            .collect()
    }

    #[test]
    fn absent_and_empty_options_take_the_native_rules() {
        assert_eq!(
            parse_validators_options(None).unwrap().rules,
            RulesMode::Native
        );
        assert_eq!(
            parse_validators_options(Some(&options("{}")))
                .unwrap()
                .rules,
            RulesMode::Native
        );
    }

    #[test]
    fn reads_each_rules_mode() {
        let consistent = options(r#"{"rules": "seampact-consistent"}"#);
        let native = options(r#"{"rules": "native"}"#);

        assert_eq!(
            parse_validators_options(Some(&consistent)).unwrap().rules,
            RulesMode::SeampactConsistent
        );
        assert_eq!(
            parse_validators_options(Some(&native)).unwrap().rules,
            RulesMode::Native
        );
    }

    #[test]
    fn options_that_are_no_object_are_refused_at_the_root() {
        for text in ["[1]", "null", "3", "\"native\""] {
            let refusals = refusals_of(text);

            assert_eq!(
                codes_and_members(&refusals),
                [("options.invalid", Some(""))],
                "{text}"
            );
            assert_eq!(refusals[0].message, "The target options are not an object.");
        }
    }

    #[test]
    fn an_unknown_key_is_refused_at_its_escaped_pointer() {
        let refusals = refusals_of(r#"{"a/b": 1, "rules": "native", "x": 2}"#);

        assert_eq!(
            codes_and_members(&refusals),
            [
                ("options.unknown", Some("/a~1b")),
                ("options.unknown", Some("/x"))
            ]
        );
        assert_eq!(
            refusals[0].message,
            "The option 'a/b' is not one this target knows; it takes 'rules'."
        );
        assert_eq!(refusals[0].fix, "Remove 'a/b' from the target's `options`.");
    }

    #[test]
    fn unknown_keys_come_in_javascript_key_order() {
        let refusals = refusals_of(r#"{"b": 1, "10": 1, "2": 1, "a": 1}"#);
        let members: Vec<_> = refusals
            .iter()
            .map(|refusal| refusal.member.as_deref().unwrap_or_default())
            .collect();

        assert_eq!(members, ["/2", "/10", "/b", "/a"]);
    }

    #[test]
    fn a_rules_value_that_is_no_mode_is_refused_with_its_json_text() {
        let cases = [
            (r#"{"rules": "strict"}"#, "\"strict\""),
            (r#"{"rules": 1.0}"#, "1"),
            (r#"{"rules": null}"#, "null"),
            (r#"{"rules": ["native"]}"#, "[\"native\"]"),
            (r#"{"rules": {"a": 1}}"#, "{\"a\":1}"),
            (r#"{"rules": true}"#, "true"),
        ];

        for (text, shown) in cases {
            let refusals = refusals_of(text);

            assert_eq!(
                codes_and_members(&refusals),
                [("options.rules.invalid", Some("/rules"))],
                "{text}"
            );
            assert_eq!(
                refusals[0].message,
                format!("The option 'rules' is {shown}, not one of native, seampact-consistent.")
            );
            assert_eq!(
                refusals[0].fix,
                "Set 'rules' to 'native' (the default) or 'seampact-consistent'."
            );
        }
    }

    #[test]
    fn an_unknown_key_and_a_bad_rules_value_are_both_refused() {
        let refusals = refusals_of(r#"{"x": 1, "rules": 2}"#);

        assert_eq!(
            codes_and_members(&refusals),
            [
                ("options.unknown", Some("/x")),
                ("options.rules.invalid", Some("/rules"))
            ]
        );
    }
}
