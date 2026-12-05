//! How an operation is reached: the access kinds the native targets tell apart.

/// The access kind of an operation, as `AccessKind.php` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessKind {
    /// No identity.
    Public,
    /// An identity when the request carries one.
    Optional,
    /// A required identity.
    Identity,
    /// A signed request.
    Signed,
}

impl AccessKind {
    /// The kind's name, as the 1.x targets write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Optional => "optional",
            Self::Identity => "identity",
            Self::Signed => "signed",
        }
    }
}
