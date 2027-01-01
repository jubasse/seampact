//! The refusal of a Python target the compatibility matrix has no row for.

use seampact_family_python::refuse_missing_matrix_row;
use seampact_plan::server_forms::Refusals;
use seampact_target::{CompatibilityMatrix, TargetId};
use seampact_target_testing::TestResult;

#[test]
fn the_fix_of_a_missing_row_names_the_package_that_holds_the_matrix() -> TestResult {
    let mut matrix = CompatibilityMatrix::parse()?;
    matrix.python_targets.clear();
    let mut refusals = Refusals::new(TargetId::new("fastapi"));

    refuse_missing_matrix_row(
        "seampact-fastapi",
        &matrix,
        "FastAPI and Starlette",
        &mut refusals,
    );

    let found = refusals.into_refusals();

    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].fix,
        "Reinstall seampact-compiler: the compatibility matrix its binary holds lacks the seampact-fastapi row."
    );

    Ok(())
}
