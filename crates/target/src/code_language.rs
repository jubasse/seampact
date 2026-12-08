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
