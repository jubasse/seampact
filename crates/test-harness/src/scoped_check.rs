//! A checklist id that a case or a whole profile proves.

/// A checklist id, proved for every target or only for the targets it names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScopedCheck {
    /// The checklist id.
    pub id: String,
    /// The targets whose reports count the id; `None` for every target.
    pub targets: Option<Vec<String>>,
}
