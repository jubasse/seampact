//! The languages the native families generate.

/// A language a native family generates and the code model prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeLanguage {
    /// PHP 8.
    Php,
    /// Python 3.
    Python,
    /// Java 17.
    Java,
}

impl CodeLanguage {
    /// The language as a message writes it.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Php => "PHP",
            Self::Python => "Python",
            Self::Java => "Java",
        }
    }
}
