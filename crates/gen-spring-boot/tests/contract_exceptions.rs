//! The exception base and the exception of each kept error code, compared with the oracle files.

mod support;

use seampact_code_model::{JAVA, print_source_file};
use seampact_gen_spring_boot::{contract_exception, contract_exception_base};
use seampact_target_testing::TestResult;

use support::{assert_prints_as_oracle, layout, oracle_text, reference};

const PERMITS: &str = " permits ";
const HEADER_END: &str = " {\n";

// The permits list of `text` with its classes sorted: the kept forms list error codes in byte
// order, where the 1.x generator listed them as the operations first reached them.
fn with_sorted_permits(text: &str) -> String {
    let Some((before, after)) = text.split_once(PERMITS) else {
        return text.to_owned();
    };
    let Some((classes, rest)) = after.split_once(HEADER_END) else {
        return text.to_owned();
    };
    let mut sorted: Vec<&str> = classes.split(", ").collect();

    sorted.sort_unstable();

    format!("{before}{PERMITS}{}{HEADER_END}{rest}", sorted.join(", "))
}

#[test]
fn the_exception_base_prints_as_its_oracle_file() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let generated = contract_exception_base(&reference.kept.errors, &layout);
    let printed = print_source_file(&generated.source_file, &JAVA);

    assert_eq!(
        printed,
        with_sorted_permits(&oracle_text(&generated.class_name)?)
    );

    Ok(())
}

#[test]
fn every_kept_error_prints_as_its_oracle_exception() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;

    for code in &reference.kept.errors {
        let Some(generated) = contract_exception(code, &layout) else {
            return Err(format!("no exception for {code}").into());
        };

        assert_prints_as_oracle(&generated)?;
    }

    Ok(())
}
