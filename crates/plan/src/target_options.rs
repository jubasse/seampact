//! The target options several targets take (ADR 0016 "Target options"), as typed values.
//!
//! A family's `Options` names each field it takes with one of these types; the defaults are the
//! ones every Node server target writes when the entry leaves the option out.

use std::fmt;

use serde::de::{self, MapAccess, Unexpected, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer};

/// What a reply outside the contract does: `strict` refuses it, `warn` sends it and warns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponsesMode {
    /// The reply is refused (the default).
    #[default]
    Strict,
    /// The reply is sent, with a warning.
    Warn,
}

impl ResponsesMode {
    /// The mode as the options and the generated settings write it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Warn => "warn",
        }
    }
}

/// What happens to an `ETag` the framework adds to a reply.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrameworkEtagMode {
    /// The framework's `ETag` is removed (the default).
    #[default]
    Strip,
    /// The framework's `ETag` is kept.
    Keep,
}

impl FrameworkEtagMode {
    /// The mode as the options and the generated settings write it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Strip => "strip",
            Self::Keep => "keep",
        }
    }
}

/// Whether a target whose placement compresses its own replies compresses a body, written
/// `off` or `{ thresholdBytes: <whole number> }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionOption {
    /// No reply is compressed.
    Off,
    /// A body of at least `threshold_bytes` bytes is compressed.
    Threshold {
        /// The smallest body compressed, in bytes.
        threshold_bytes: u64,
    },
}

/// The threshold a body is compressed from when the entry leaves `compression` out.
pub const DEFAULT_COMPRESSION_THRESHOLD_BYTES: u64 = 1024;

const COMPRESSION_OFF: &str = "off";

impl Default for CompressionOption {
    fn default() -> Self {
        Self::Threshold {
            threshold_bytes: DEFAULT_COMPRESSION_THRESHOLD_BYTES,
        }
    }
}

impl<'de> Deserialize<'de> for CompressionOption {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(CompressionOptionVisitor)
    }
}

struct CompressionOptionVisitor;

impl<'de> Visitor<'de> for CompressionOptionVisitor {
    type Value = CompressionOption;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("'off' or { thresholdBytes: <whole number> }")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
        if text == COMPRESSION_OFF {
            return Ok(CompressionOption::Off);
        }

        Err(E::invalid_value(Unexpected::Str(text), &self))
    }

    fn visit_map<A: MapAccess<'de>>(self, members: A) -> Result<Self::Value, A::Error> {
        let threshold = CompressionThreshold::deserialize(MapAccessDeserializer::new(members))?;

        Ok(CompressionOption::Threshold {
            threshold_bytes: threshold.threshold_bytes,
        })
    }
}

// The object form of `compression`: its one member.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CompressionThreshold {
    threshold_bytes: u64,
}

#[cfg(test)]
mod tests {
    use seampact_json::{JsonValue, from_json_value};

    use super::*;

    fn read<T: serde::de::DeserializeOwned>(json_text: &str) -> Result<T, String> {
        let parsed: serde_json::Value = serde_json::from_str(json_text).unwrap();
        let value = JsonValue::try_from(parsed).unwrap();

        from_json_value(&value).map_err(|error| error.to_string())
    }

    #[test]
    fn reads_the_responses_and_framework_etag_modes() {
        assert_eq!(read::<ResponsesMode>("\"warn\""), Ok(ResponsesMode::Warn));
        assert_eq!(
            read::<FrameworkEtagMode>("\"keep\""),
            Ok(FrameworkEtagMode::Keep)
        );
        assert!(read::<ResponsesMode>("\"loose\"").is_err());
        assert!(read::<FrameworkEtagMode>("\"Strip\"").is_err());
    }

    #[test]
    fn defaults_to_strict_strip_and_1024_bytes() {
        assert_eq!(ResponsesMode::default().as_str(), "strict");
        assert_eq!(FrameworkEtagMode::default().as_str(), "strip");
        assert_eq!(
            CompressionOption::default(),
            CompressionOption::Threshold {
                threshold_bytes: 1024
            }
        );
    }

    #[test]
    fn reads_compression_off_or_a_whole_threshold() {
        assert_eq!(read("\"off\""), Ok(CompressionOption::Off));
        assert_eq!(
            read("{ \"thresholdBytes\": 2048 }"),
            Ok(CompressionOption::Threshold {
                threshold_bytes: 2048
            })
        );
        // `Number.isInteger` holds for `2048.0` and `2.048e3`.
        assert_eq!(
            read("{ \"thresholdBytes\": 2.048e3 }"),
            Ok(CompressionOption::Threshold {
                threshold_bytes: 2048
            })
        );
    }

    #[test]
    fn refuses_any_other_compression_value() {
        for json_text in [
            "\"on\"",
            "true",
            "{}",
            "{ \"thresholdBytes\": -1 }",
            "{ \"thresholdBytes\": 1.5 }",
            "{ \"thresholdBytes\": 1024, \"level\": 6 }",
        ] {
            assert!(read::<CompressionOption>(json_text).is_err(), "{json_text}");
        }
    }
}
