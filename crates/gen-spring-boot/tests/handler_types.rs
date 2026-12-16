//! The endpoints interfaces and the composed annotations, compared with the oracle files, and the
//! paths the Spring pattern refuses.

mod support;

use seampact_gen_spring_boot::{
    GeneratedType, OperationTypes, PageForms, SpringLayout, Springdoc, composed_annotation,
    endpoints_types, spring_pattern,
};
use seampact_ir::{Operation, Response};
use seampact_target::{IrLocation, TargetFailure};
use seampact_target_testing::TestResult;

use support::{assert_prints_as_oracle, assert_prints_as_oracle_in, layout, reference, refusals};

const NATIVE_DOCS_TREE: &str = "native-docs-true";

struct NoSpringPages;

impl PageForms for NoSpringPages {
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
fn every_endpoints_interface_prints_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let pages = NoSpringPages;
    let operation_types = OperationTypes::new(&layout, &pages);
    let mut refusals = refusals();
    let interfaces = endpoints_types(&layout, None, &operation_types, &mut refusals)?;

    for interface in &interfaces {
        assert_prints_as_oracle(interface)?;
    }

    assert!(!interfaces.is_empty(), "no endpoints interface was built");
    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}

#[test]
fn springdoc_annotates_every_endpoints_interface_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let pages = NoSpringPages;
    let operation_types = OperationTypes::new(&layout, &pages);
    let mut refusals = refusals();
    let interfaces = endpoints_types(&layout, Some(&Springdoc), &operation_types, &mut refusals)?;

    for interface in &interfaces {
        assert_prints_as_oracle_in(NATIVE_DOCS_TREE, interface)?;
    }

    assert!(!interfaces.is_empty(), "no endpoints interface was built");
    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}

#[test]
fn every_composed_annotation_prints_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let mut refusals = refusals();

    for kept in &reference.kept.operations {
        let Some(operation) = reference.ir.operations.get(kept.index) else {
            return Err(format!("no operation at {}", kept.index).into());
        };
        let at = IrLocation::operation_location(kept.index, operation.id.clone());
        let Some(annotation) = composed_annotation(&layout, operation, "", &at, &mut refusals)
        else {
            return Err(format!("no annotation for {}", operation.id).into());
        };

        assert_prints_as_oracle(&annotation)?;
    }

    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}

#[test]
fn a_path_variable_becomes_a_numbered_placeholder() {
    let mut refusals = refusals();
    let pattern = spring_pattern(
        "/v1/tasks/{id}/notes/{note}",
        &IrLocation::root(),
        &mut refusals,
    );

    assert_eq!(pattern.as_deref(), Some("/v1/tasks/{p1}/notes/{p2}"));
    assert_eq!(refusals.into_refusals(), Vec::new());
}

#[test]
fn a_segment_spring_reads_as_syntax_is_refused_by_name() {
    let cases = [
        ("/tasks/a{id}", "path.segment.mixed.unsupported"),
        ("/tasks/a*b", "path.segment.literal.unsupported"),
        ("/tasks/caf\u{e9}", "path.segment.encoded.unsupported"),
        ("/tasks/a b", "path.segment.encoded.unsupported"),
    ];

    for (path, code) in cases {
        let mut refusals = refusals();
        let pattern = spring_pattern(path, &IrLocation::root(), &mut refusals);
        let codes: Vec<String> = refusals
            .into_refusals()
            .into_iter()
            .map(|refusal| refusal.code)
            .collect();

        assert_eq!(pattern, None, "path {path:?}");
        assert_eq!(codes, [code], "path {path:?}");
    }
}
