//! What an entry asks of its framework's own OpenAPI document.

/// The entry's `frameworkDocs`: keep the framework's own document, or switch it off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FrameworkDocs {
    /// The framework's document stays; the default.
    #[default]
    Keep,
    /// The target switches the framework's document off.
    Off,
}

/// What a server target does when its entry asks for `frameworkDocs: off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameworkDocsOff {
    /// The code it generates switches the framework's document off.
    Switched,
    /// It writes no switch, so the entry is refused.
    Refused {
        /// The fix of the framework; a general one when absent.
        fix: Option<&'static str>,
    },
}

impl FrameworkDocs {
    /// The switch as the app config writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Off => "off",
        }
    }
}
