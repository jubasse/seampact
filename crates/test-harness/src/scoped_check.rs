//! A checklist id that a case or a whole profile proves.

use crate::target_variant::base_target_of;

/// A checklist id, proved for every target or only for the targets it names.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScopedCheck {
    /// The checklist id.
    pub id: String,
    /// The targets whose reports count the id; `None` for every target.
    pub targets: Option<Vec<String>>,
}

impl ScopedCheck {
    /// Whether a report of `report_target` counts the id, a target variant counting as its
    /// target.
    #[must_use]
    pub fn counts_for(&self, report_target: &str) -> bool {
        let target = base_target_of(report_target);

        self.targets
            .as_ref()
            .is_none_or(|targets| targets.iter().any(|named| named == target))
    }
}
