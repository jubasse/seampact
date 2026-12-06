//! Where a target hands its handler the principal and the scopes.

/// On the generated input, or on the target's own request class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandlerAccessPlacement {
    /// The input class takes `principal` and `scopes` beside its wire parts (Symfony).
    Input,
    /// The target's request class reads them from the boundary state; the input holds the wire
    /// parts only (Laravel).
    Request,
}
