//! The options every Node server target takes (ADR 0016 "Target options"): what a reply outside
//! the contract does, whether JSON success replies are validated, and what happens to an `ETag`
//! the framework adds, and the readers of one raw option value.

use seampact_family_validators::{RulesMode, parse_validators_options};
use seampact_js::{FiniteNumber, js_key_order};
use seampact_json::{JsonNumber, JsonObject, JsonValue, stringify_json};
use seampact_plan::target_options::{
    CompressionOption, DEFAULT_COMPRESSION_THRESHOLD_BYTES, FrameworkEtagMode, ResponsesMode,
};
use seampact_target::{IrLocation, Refusal, Refused, refusal_code as target_refusal_code};
use serde::Deserialize;

use crate::refusal_code;

const THRESHOLD_BYTES_KEY: &str = "thresholdBytes";
const COMPRESSION_OFF: &str = "off";

/// The options every Node server target takes, parsed.
///
/// `Deserialize` is the trait bound of a target definition's options; the options are read by
/// [`parse_node_server_options`], which words each refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeServerOptions {
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
    /// What happens to an `ETag` the framework adds.
    pub framework_etag: FrameworkEtagMode,
    /// False leaves a request the contract does not serve (a 404 or 405 path) to the app.
    pub catch_all: bool,
    /// Whether and from what size a reply is compressed.
    pub compression: CompressionOption,
    /// The `rules` of the target's own validators, present when the entry writes it.
    pub rules: Option<RulesMode>,
}

impl Default for NodeServerOptions {
    fn default() -> Self {
        Self {
            responses: ResponsesMode::default(),
            body_validation: false,
            framework_etag: FrameworkEtagMode::default(),
            catch_all: true,
            compression: CompressionOption::default(),
            rules: None,
        }
    }
}

/// The settings the registration may override; the rest of the options are fixed at generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponseSettingsOptions {
    /// What a reply outside the contract does.
    pub responses: ResponsesMode,
    /// Whether the JSON success replies are validated.
    pub body_validation: bool,
}

/// The options the generated settings object carries; the registration may override them.
#[must_use]
pub fn response_settings_of(options: &NodeServerOptions) -> ResponseSettingsOptions {
    ResponseSettingsOptions {
        responses: options.responses,
        body_validation: options.body_validation,
    }
}

/// The member `key` of the raw options when it has one, else `fallback`.
#[must_use]
pub fn option_value<'raw>(
    raw: &'raw JsonObject,
    key: &str,
    fallback: &'raw JsonValue,
) -> &'raw JsonValue {
    raw.get(key).unwrap_or(fallback)
}

/// The responses mode `value` writes, if it is one.
#[must_use]
pub fn responses_mode_of(value: &JsonValue) -> Option<ResponsesMode> {
    [ResponsesMode::Strict, ResponsesMode::Warn]
        .into_iter()
        .find(|mode| value.as_text() == Some(mode.as_str()))
}

/// The framework `ETag` mode `value` writes, if it is one.
#[must_use]
pub fn framework_etag_mode_of(value: &JsonValue) -> Option<FrameworkEtagMode> {
    [FrameworkEtagMode::Strip, FrameworkEtagMode::Keep]
        .into_iter()
        .find(|mode| value.as_text() == Some(mode.as_str()))
}

/// The compression option `value` writes, if it is `off` or `{ thresholdBytes: <whole number> }`.
///
/// Any non-negative integer-valued double is read, as the number JavaScript holds.
#[must_use]
pub fn compression_option_of(value: &JsonValue) -> Option<CompressionOption> {
    if value.as_text() == Some(COMPRESSION_OFF) {
        return Some(CompressionOption::Off);
    }

    let JsonValue::Object(members) = value else {
        return None;
    };

    if members.len() != 1 {
        return None;
    }

    let JsonValue::Number(threshold) = members.get(THRESHOLD_BYTES_KEY)? else {
        return None;
    };

    if !threshold.is_integer() || threshold.to_f64() < 0.0 {
        return None;
    }

    Some(CompressionOption::Threshold {
        threshold_bytes: FiniteNumber::new(threshold.to_f64())?,
    })
}

/// What a target's placement lets its entry's `options` name beyond the options every Node server
/// target takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AcceptedNodeServerOptions {
    /// True for a placement that compresses its own replies, which takes `compression`.
    pub compression: bool,
    /// True for a target whose own validators take `rules: native | seampact-consistent`.
    pub rules: bool,
    /// The keys the target parses itself; accepted here and listed in the unknown-key refusal.
    pub target_keys: &'static [&'static str],
}

const RESPONSES_KEY: &str = "responses";
const BODY_VALIDATION_KEY: &str = "bodyValidation";
const FRAMEWORK_ETAG_KEY: &str = "frameworkEtag";
const CATCH_ALL_KEY: &str = "catchAll";
const COMPRESSION_KEY: &str = "compression";
const RULES_KEY: &str = "rules";

/// The values each option reads as when the entry leaves it out.
struct DefaultOptionValues {
    responses: JsonValue,
    body_validation: JsonValue,
    framework_etag: JsonValue,
    catch_all: JsonValue,
    compression: JsonValue,
}

fn default_option_values() -> DefaultOptionValues {
    let defaults = NodeServerOptions::default();
    DefaultOptionValues {
        responses: JsonValue::text(defaults.responses.as_str()),
        body_validation: JsonValue::Bool(defaults.body_validation),
        framework_etag: JsonValue::text(defaults.framework_etag.as_str()),
        catch_all: JsonValue::Bool(defaults.catch_all),
        compression: JsonValue::object([(
            THRESHOLD_BYTES_KEY,
            JsonValue::Number(JsonNumber::from_i64(DEFAULT_COMPRESSION_THRESHOLD_BYTES)),
        )]),
    }
}

/// Accepts `{}`, `responses: strict | warn`, `bodyValidation: true | false`,
/// `frameworkEtag: strip | keep`, `catchAll: true | false` and, where accepted,
/// `compression: off` or `compression: { thresholdBytes: <whole number> }` and
/// `rules: native | seampact-consistent`; the target's own keys are left to it; any other key or
/// value is refused. Absent options read as `{}`.
///
/// # Errors
///
/// `options.invalid` for options that are not an object, `options.unknown` for each other key,
/// and one `options.<name>.invalid` per option with a value it does not take.
pub fn parse_node_server_options(
    raw: Option<&JsonValue>,
    accepted: &AcceptedNodeServerOptions,
) -> Result<NodeServerOptions, Refused> {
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

    let mut known_keys: Vec<&str> = vec![
        RESPONSES_KEY,
        BODY_VALIDATION_KEY,
        FRAMEWORK_ETAG_KEY,
        CATCH_ALL_KEY,
    ];

    if accepted.compression {
        known_keys.push(COMPRESSION_KEY);
    }

    if accepted.rules {
        known_keys.push(RULES_KEY);
    }

    known_keys.extend(accepted.target_keys);

    let mut refusals: Vec<Refusal> = js_key_order(options.iter())
        .filter(|(key, _)| !known_keys.contains(&key.as_str()))
        .map(|(key, _)| refuse_unknown_option(key, &known_keys))
        .collect();
    let defaults = default_option_values();
    let written = WrittenOptions {
        responses: option_value(options, RESPONSES_KEY, &defaults.responses),
        body_validation: option_value(options, BODY_VALIDATION_KEY, &defaults.body_validation),
        framework_etag: option_value(options, FRAMEWORK_ETAG_KEY, &defaults.framework_etag),
        catch_all: option_value(options, CATCH_ALL_KEY, &defaults.catch_all),
        compression: option_value(options, COMPRESSION_KEY, &defaults.compression),
    };
    let rules = options.contains_key(RULES_KEY).then(|| {
        let written_rules = options.get(RULES_KEY).cloned().unwrap_or(JsonValue::Null);

        parse_validators_options(Some(&JsonValue::object([(RULES_KEY, written_rules)])))
    });
    let read = read_written_options(&written, &mut refusals);

    let rules_options = match rules {
        Some(Err(Refused(rules_refusals))) => {
            if known_keys.contains(&RULES_KEY) {
                refusals.extend(rules_refusals);
            }

            return Err(Refused(refusals));
        }
        Some(Ok(parsed)) => Some(parsed.rules),
        None => None,
    };

    let Some(read) = read.filter(|_| refusals.is_empty()) else {
        return Err(Refused(refusals));
    };

    Ok(NodeServerOptions {
        responses: read.responses,
        body_validation: read.body_validation,
        framework_etag: read.framework_etag,
        catch_all: read.catch_all,
        compression: read.compression,
        rules: rules_options,
    })
}

/// The values the entry writes for the options every Node server target takes, or their defaults.
struct WrittenOptions<'written> {
    responses: &'written JsonValue,
    body_validation: &'written JsonValue,
    framework_etag: &'written JsonValue,
    catch_all: &'written JsonValue,
    compression: &'written JsonValue,
}

/// The options every Node server target takes, each read from its written value.
struct ReadOptions {
    responses: ResponsesMode,
    body_validation: bool,
    framework_etag: FrameworkEtagMode,
    catch_all: bool,
    compression: CompressionOption,
}

/// The options when every written value is one the option takes; each other value is refused on
/// `refusals`, in the order the options are read.
fn read_written_options(
    written: &WrittenOptions<'_>,
    refusals: &mut Vec<Refusal>,
) -> Option<ReadOptions> {
    let responses = responses_mode_of(written.responses);
    let body_validation = bool_of(written.body_validation);
    let framework_etag = framework_etag_mode_of(written.framework_etag);
    let catch_all = bool_of(written.catch_all);
    let compression = compression_option_of(written.compression);

    if responses.is_none() {
        refusals.push(refuse_invalid_option(&InvalidOption {
            code: seampact_plan::refusal_code::OPTIONS_RESPONSES_INVALID,
            key: RESPONSES_KEY,
            written: written.responses,
            expected: "one of strict, warn",
            fix: "Set 'responses' to 'strict' (the default) or 'warn'.",
        }));
    }

    if body_validation.is_none() {
        refusals.push(refuse_invalid_option(&InvalidOption {
            code: seampact_plan::refusal_code::OPTIONS_BODY_VALIDATION_INVALID,
            key: BODY_VALIDATION_KEY,
            written: written.body_validation,
            expected: "true or false",
            fix: "Set 'bodyValidation' to true or false (the default).",
        }));
    }

    if framework_etag.is_none() {
        refusals.push(refuse_invalid_option(&InvalidOption {
            code: seampact_plan::refusal_code::OPTIONS_FRAMEWORK_ETAG_INVALID,
            key: FRAMEWORK_ETAG_KEY,
            written: written.framework_etag,
            expected: "one of strip, keep",
            fix: "Set 'frameworkEtag' to 'strip' (the default) or 'keep'.",
        }));
    }

    if catch_all.is_none() {
        refusals.push(refuse_invalid_option(&InvalidOption {
            code: seampact_plan::refusal_code::OPTIONS_CATCH_ALL_INVALID,
            key: CATCH_ALL_KEY,
            written: written.catch_all,
            expected: "true or false",
            fix: "Set 'catchAll' to true (the default) or false, which leaves an unserved path to the app.",
        }));
    }

    if compression.is_none() {
        refusals.push(refuse_invalid_option(&InvalidOption {
            code: refusal_code::OPTIONS_COMPRESSION_INVALID,
            key: COMPRESSION_KEY,
            written: written.compression,
            expected: "'off' or { thresholdBytes: <whole number> }",
            fix: "Set 'compression' to 'off', to { thresholdBytes: 2048 } for another threshold, or leave it out for 1024 bytes.",
        }));
    }

    Some(ReadOptions {
        responses: responses?,
        body_validation: body_validation?,
        framework_etag: framework_etag?,
        catch_all: catch_all?,
        compression: compression?,
    })
}

/// An option whose value is not one it takes.
struct InvalidOption<'written> {
    code: &'static str,
    key: &'static str,
    written: &'written JsonValue,
    expected: &'static str,
    fix: &'static str,
}

fn refuse_invalid_option(invalid: &InvalidOption<'_>) -> Refusal {
    let InvalidOption {
        code,
        key,
        written,
        expected,
        fix,
    } = *invalid;

    Refusal::new(
        code,
        format!(
            "The option '{key}' is {}, not {expected}.",
            stringify_json(written)
        ),
        fix,
    )
    .with_member(format!("/{key}"))
}

fn bool_of(value: &JsonValue) -> Option<bool> {
    match value {
        JsonValue::Bool(flag) => Some(*flag),
        _ => None,
    }
}

fn refuse_unknown_option(key: &str, known_keys: &[&str]) -> Refusal {
    let known: Vec<String> = known_keys
        .iter()
        .map(|known| format!("'{known}'"))
        .collect();

    Refusal::new(
        target_refusal_code::OPTIONS_UNKNOWN,
        format!(
            "The option '{key}' is not one this target knows; it takes {}.",
            known.join(", ")
        ),
        format!("Remove '{key}' from the target's `options`."),
    )
    .with_member(IrLocation::root().below(&[key]).member)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod value_readers_tests;
