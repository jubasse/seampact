//! What the operation types ask of the paging styles, which the target's paging module answers.

use seampact_ir::{Operation, Response};
use seampact_target::TargetFailure;

use crate::java_file_names::GeneratedType;
use crate::spring_layout::SpringLayout;

/// The input component that carries the Spring Data `Pageable`, and its injection id.
pub const PAGEABLE_COMPONENT: &str = "pageable";

/// The paging decisions an operation's types depend on: the `springPage` style hands the handler a
/// Spring Data `Pageable` and takes a `Page` back, every other style keeps a generated page record.
pub trait PageForms {
    /// Whether `operation` is a list paged by the `springPage` style.
    fn is_spring_page_list(&self, operation: &Operation) -> bool;

    /// The page record of the list `operation` whose page response is `response`, `None` for a
    /// `springPage` list or an operation with no paging style.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    fn page_record(
        &self,
        operation: &Operation,
        response: &Response,
        layout: &SpringLayout<'_>,
    ) -> Result<Option<GeneratedType>, TargetFailure>;
}
