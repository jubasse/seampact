//! The schema records, the enums and the redaction constant, compared with the oracle files.

mod support;

use seampact_gen_spring_boot::{enum_type, object_record, redaction_type};
use seampact_ir::Schema;
use seampact_target_testing::TestResult;

use support::{assert_prints_as_oracle, layout, reference, refusals};

#[test]
fn every_kept_object_schema_prints_as_its_oracle_record() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let mut refusals = refusals();

    for schema_id in &reference.kept.objects {
        let Some(Schema::Object(object)) = reference.ir.schemas.get(schema_id.as_str()) else {
            return Err(format!("the kept schema {schema_id} is no object").into());
        };
        let Some(class_name) = layout.schema_class(schema_id) else {
            return Err(format!("no class for {schema_id}").into());
        };
        let generated = object_record(class_name, object, &layout, &mut refusals)?;

        assert_prints_as_oracle(&generated)?;
    }

    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}

#[test]
fn every_kept_enum_prints_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let mut refusals = refusals();

    for enum_id in &reference.kept.enums {
        let Some(enumeration) = reference.ir.enums.get(enum_id.as_str()) else {
            return Err(format!("the kept enum {enum_id} is missing").into());
        };
        let Some(class_name) = layout.enum_class(enum_id) else {
            return Err(format!("no class for {enum_id}").into());
        };
        let generated = enum_type(class_name, enumeration, &layout, &mut refusals)?;

        assert_prints_as_oracle(&generated)?;
    }

    assert_eq!(refusals.into_refusals(), Vec::new());

    Ok(())
}

#[test]
fn the_redaction_constant_prints_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;

    assert_prints_as_oracle(&redaction_type(&layout))
}
