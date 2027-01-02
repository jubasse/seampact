//! The languages the native families generate.

/// A language a native family generates; the code model prints each but Go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeLanguage {
    /// PHP 8.
    Php,
    /// Python 3.
    Python,
    /// Java 17.
    Java,
    /// Go, whose family writes its own text.
    Go,
}

impl CodeLanguage {
    /// The language as a message writes it.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Php => "PHP",
            Self::Python => "Python",
            Self::Java => "Java",
            Self::Go => "Go",
        }
    }
}
