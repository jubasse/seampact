//! The profile of a suite run.

use std::fmt;

/// How the suite reads responses and which cases apply (ADR 0015 "Suite profiles").
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SuiteProfile {
    /// The bare responses.
    Default,
    /// Hand-written hooks and no adapter.
    HandWritten,
    /// The boot tests.
    Boot,
    /// The format and paging style of a convention pack, by name.
    Pack(String),
    /// An adapter, by name.
    Adapter(String),
}

impl SuiteProfile {
    /// The profile a text names, `None` when it names none.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let is_name = |name: &str| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        };
        let named = |prefix: &str| text.strip_prefix(prefix).filter(|name| is_name(name));

        match text {
            "default" => Some(Self::Default),
            "hand-written" => Some(Self::HandWritten),
            "boot" => Some(Self::Boot),
            _ => named("pack:")
                .map(|name| Self::Pack(name.to_owned()))
                .or_else(|| named("adapter:").map(|name| Self::Adapter(name.to_owned()))),
        }
    }
}

impl fmt::Display for SuiteProfile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => formatter.write_str("default"),
            Self::HandWritten => formatter.write_str("hand-written"),
            Self::Boot => formatter.write_str("boot"),
            Self::Pack(name) => write!(formatter, "pack:{name}"),
            Self::Adapter(name) => write!(formatter, "adapter:{name}"),
        }
    }
}
