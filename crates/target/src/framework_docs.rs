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
