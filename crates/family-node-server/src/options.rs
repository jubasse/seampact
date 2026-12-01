//! The options every Node server target takes (ADR 0016 "Target options"): what a reply outside
//! the contract does, whether JSON success replies are validated, and what happens to an `ETag`
//! the framework adds, and the readers of one raw option value.

use seampact_family_validators::RulesMode;
use seampact_json::{JsonObject, JsonValue, MAX_SAFE_INTEGER, js_integer_in_range};
use seampact_plan::target_options::{CompressionOption, FrameworkEtagMode, ResponsesMode};

const THRESHOLD_BYTES_KEY: &str = "thresholdBytes";
const COMPRESSION_OFF: &str = "off";

/// The options every Node server target takes, parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
/// A threshold beyond 2^53 - 1 is not read: the number is no exact count of bytes.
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

    let threshold_bytes = js_integer_in_range(threshold, 0..=MAX_SAFE_INTEGER).ok()?;

    Some(CompressionOption::Threshold {
        threshold_bytes: u64::try_from(threshold_bytes).ok()?,
    })
}
