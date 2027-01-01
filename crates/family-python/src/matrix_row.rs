//! The refusal of an entry whose target has no row in the compatibility matrix: without it the
//! boot check would not know the framework versions `generate` accepted, so every Python target
//! fails closed rather than serve unchecked.

use seampact_plan::server_forms::Refusals;
use seampact_target::{CompatibilityMatrix, IrLocation};

/// The refusal code of a target with no matrix row.
pub const MATRIX_ROW_MISSING: &str = "config.matrix.row-missing";

/// Refuses the entry of `package` when `matrix` has no Python row for it; `frameworks` names
/// what the row pins, as messages read it (`FastAPI and Starlette`).
pub fn refuse_missing_matrix_row(
    package: &str,
    matrix: &CompatibilityMatrix,
    frameworks: &str,
    refusals: &mut Refusals,
) {
    if matrix
        .python_targets
        .iter()
        .any(|row| row.package == package)
    {
        return;
    }

    refusals.add(
        MATRIX_ROW_MISSING,
        format!(
            "The compatibility matrix has no row for {package}, so the boot check would not know the {frameworks} versions generate accepted."
        ),
        &format!(
            "Reinstall seampact-compiler: the compatibility matrix its binary holds lacks the {package} row."
        ),
        &IrLocation::root(),
    );
}
