//! The target options several targets take (ADR 0016 "Target options"), as typed values.
//!
//! A family's `Options` names each field it takes with one of these types; the defaults are the
//! ones every Node server or front target writes when the entry leaves the option out.

mod enumerated_option;
mod flag_option;
mod indent_option;

use std::fmt;

use seampact_js::FiniteNumber;
use serde::de::{self, MapAccess, Unexpected, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer};

pub use enumerated_option::{
    EnumeratedOption, read_enumerated_option, read_optional_enumerated_option,
};
pub use flag_option::read_flag_option;
pub use indent_option::read_indent_option;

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

/// Whose value rules the generated validation uses: `native` renders the framework's or the
/// validator library's own rule wherever it has one, `seampact-consistent` renders the generated
/// checks, which give the contract's verdict on every target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RulesMode {
    /// The framework's or the library's own rules (the default).
    #[default]
    Native,
    /// The generated checks.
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

/// Whether a target whose placement compresses its own replies compresses a body, written
/// `off` or `{ thresholdBytes: <whole number> }`; the number is the double JavaScript reads, so one
/// beyond 2^53 is accepted and written as its ECMAScript number text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionOption {
    /// No reply is compressed.
    Off,
    /// A body of at least `threshold_bytes` bytes is compressed.
    Threshold {
        /// The smallest body compressed, in bytes: a non-negative whole number.
        threshold_bytes: FiniteNumber,
    },
}

/// The threshold a body is compressed from when the entry leaves `compression` out.
pub const DEFAULT_COMPRESSION_THRESHOLD_BYTES: i64 = 1024;

const COMPRESSION_OFF: &str = "off";

impl Default for CompressionOption {
    fn default() -> Self {
        Self::Threshold {
            threshold_bytes: FiniteNumber::from_i64(DEFAULT_COMPRESSION_THRESHOLD_BYTES),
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
    #[serde(deserialize_with = "whole_threshold")]
    threshold_bytes: FiniteNumber,
}

fn whole_threshold<'de, D: Deserializer<'de>>(deserializer: D) -> Result<FiniteNumber, D::Error> {
    let written = f64::deserialize(deserializer)?;

    FiniteNumber::new(written)
        .filter(|number| number.is_integer() && number.get() >= 0.0)
        .ok_or_else(|| {
            de::Error::invalid_value(Unexpected::Float(written), &"a non-negative whole number")
        })
}

/// How a front target's queries answer a declared error (`errors`): thrown into the query
/// library's error state, or the whole result returned as data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FrontErrors {
    /// Thrown as the client's `ContractError` (the default).
    #[default]
    Throw,
    /// The whole result returned as data.
    Data,
}

impl FrontErrors {
    /// The words of the option with their values, the default first.
    pub const VALUES: &'static [(&'static str, Self)] =
        &[("throw", Self::Throw), ("data", Self::Data)];

    /// The value as the options write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Throw => "throw",
            Self::Data => "data",
        }
    }
}

/// What a front target's mutation invalidates (`invalidate`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InvalidateMode {
    /// The queries of the resource the mutation changes (the default).
    #[default]
    Resource,
    /// Nothing.
    Off,
}

impl InvalidateMode {
    /// The words of the option with their values, the default first.
    pub const VALUES: &'static [(&'static str, Self)] =
        &[("resource", Self::Resource), ("off", Self::Off)];

    /// The value as the options write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resource => "resource",
            Self::Off => "off",
        }
    }
}

/// How long a front target's query stays fresh (`staleTime`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StaleTimeMode {
    /// The query library's own default (the default).
    #[default]
    Off,
    /// The contract's `max-age`.
    Contract,
}

impl StaleTimeMode {
    /// The words of the option with their values, the default first.
    pub const VALUES: &'static [(&'static str, Self)] =
        &[("off", Self::Off), ("contract", Self::Contract)];

    /// The value as the options write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Contract => "contract",
        }
    }
}

/// Whether a front target plans an infinite query for each paged query whose style allows one
/// (`infinite`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InfiniteMode {
    /// Planned (the default).
    #[default]
    On,
    /// Not planned.
    Off,
}

impl InfiniteMode {
    /// The words of the option with their values, the default first.
    pub const VALUES: &'static [(&'static str, Self)] = &[("on", Self::On), ("off", Self::Off)];

    /// The value as the options write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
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
    fn reads_the_rules_mode_by_the_word_the_option_writes() {
        assert_eq!(
            read::<RulesMode>("\"seampact-consistent\""),
            Ok(RulesMode::SeampactConsistent)
        );
        assert_eq!(
            RulesMode::SeampactConsistent.as_str(),
            "seampact-consistent"
        );
        assert_eq!(RulesMode::default(), RulesMode::Native);
        assert!(read::<RulesMode>("\"SeampactConsistent\"").is_err());
    }

    #[test]
    fn defaults_to_strict_strip_and_1024_bytes() {
        assert_eq!(ResponsesMode::default().as_str(), "strict");
        assert_eq!(FrameworkEtagMode::default().as_str(), "strip");
        assert_eq!(
            CompressionOption::default(),
            CompressionOption::Threshold {
                threshold_bytes: FiniteNumber::from_i64(1024)
            }
        );
    }

    #[test]
    fn reads_compression_off_or_a_whole_threshold() {
        assert_eq!(read("\"off\""), Ok(CompressionOption::Off));
        assert_eq!(
            read("{ \"thresholdBytes\": 2048 }"),
            Ok(CompressionOption::Threshold {
                threshold_bytes: FiniteNumber::from_i64(2048)
            })
        );
        // `Number.isInteger` holds for `2048.0` and `2.048e3`.
        assert_eq!(
            read("{ \"thresholdBytes\": 2.048e3 }"),
            Ok(CompressionOption::Threshold {
                threshold_bytes: FiniteNumber::from_i64(2048)
            })
        );
    }

    #[test]
    fn reads_the_front_switches_and_defaults_to_their_first_value() {
        assert_eq!(read::<FrontErrors>("\"data\""), Ok(FrontErrors::Data));
        assert_eq!(read::<InvalidateMode>("\"off\""), Ok(InvalidateMode::Off));
        assert_eq!(
            read::<StaleTimeMode>("\"contract\""),
            Ok(StaleTimeMode::Contract)
        );
        assert_eq!(read::<InfiniteMode>("\"off\""), Ok(InfiniteMode::Off));
        assert!(read::<FrontErrors>("\"result\"").is_err());
        assert!(read::<InfiniteMode>("true").is_err());

        let defaults = [
            FrontErrors::default().as_str(),
            InvalidateMode::default().as_str(),
            StaleTimeMode::default().as_str(),
            InfiniteMode::default().as_str(),
        ];

        assert_eq!(defaults, ["throw", "resource", "off", "on"]);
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
