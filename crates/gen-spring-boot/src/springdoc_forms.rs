//! What the endpoints interfaces ask of the native documentation, which the target's springdoc
//! module answers.

use seampact_code_model::Attribute;
use seampact_ir::Operation;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::java_file_names::JavaFileNames;
use crate::operation_types::OperationTypes;

/// The springdoc annotations of an endpoints method, written when the entry asks for native docs.
pub trait SpringdocForms {
    /// The `@Operation` annotation of the handler method of `operation`, found at `at`; the
    /// bodies of its responses are typed through `operation_types`, and every class is written
    /// through `names`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    fn operation_annotation(
        &self,
        operation: &Operation,
        at: &IrLocation,
        operation_types: &OperationTypes<'_, '_>,
        names: &mut JavaFileNames<'_, '_>,
        refusals: &mut Refusals,
    ) -> Result<Attribute, TargetFailure>;

    /// The annotation that hides the input parameter from the documentation.
    fn hidden_input_annotation(&self, names: &mut JavaFileNames<'_, '_>) -> Attribute;
}
