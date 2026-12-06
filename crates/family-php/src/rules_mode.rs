//! Whose value rules the generated validation uses (ADR 0009 `rules`).

/// The framework's own rules where it has one, or generated rules with ADR 0003's meaning.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum RulesMode {
    /// The framework's own rules; the default.
    #[default]
    Native,
    /// The generated rules.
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
