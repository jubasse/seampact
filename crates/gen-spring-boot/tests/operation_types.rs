//! The input records, results and error results of the kept operations, compared with the oracle
//! files.

mod support;

use seampact_gen_spring_boot::{GeneratedType, OperationTypes, PageForms, SpringLayout};
use seampact_ir::{Operation, Response};
use seampact_target::{IrLocation, TargetFailure};
use seampact_target_testing::TestResult;

use support::{assert_prints_as_oracle, layout, reference, refusals};

// No paging style is the Spring one, and the page records are the paging module's.
struct GeneratedPages;

impl PageForms for GeneratedPages {
    fn is_spring_page_list(&self, _operation: &Operation) -> bool {
        false
    }

    fn page_record(
        &self,
        _operation: &Operation,
        _response: &Response,
        _layout: &SpringLayout<'_>,
    ) -> Result<Option<GeneratedType>, TargetFailure> {
        Ok(None)
    }
}

#[test]
fn every_kept_operation_prints_its_inputs_and_results_as_the_oracle_files() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let pages = GeneratedPages;
    let builder = OperationTypes::new(&layout, &pages);
    let mut refusals = refusals();
    let mut printed = 0;

    for kept in &reference.kept.operations {
        let Some(operation) = reference.ir.operations.get(kept.index) else {
            return Err(format!("no operation at {}", kept.index).into());
        };
        let at = IrLocation::operation_location(kept.index, operation.id.clone());
        let mut generated = builder.input_types(operation, &at, &mut refusals)?;

        generated.extend(builder.result_types(operation)?);

        for generated_type in &generated {
            assert_prints_as_oracle(generated_type)?;
            printed += 1;
        }
    }

    assert_eq!(refusals.into_refusals(), Vec::new());
    assert!(printed > 0, "no type was compared");

    Ok(())
}
