//! The Spring Security beans, compared with the oracle files of the trees that generate them.

mod support;

use seampact_gen_spring_boot::{SpringSecurityMode, security_types};
use seampact_target_testing::TestResult;

use support::{assert_prints_as_oracle_in, layout, reference};

const BOUNDARY_BEAN: &str = "tasksSeampactBoundary";

#[test]
fn the_matchers_and_the_refusals_beans_print_as_the_oracle_files() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let generated = security_types(&layout, SpringSecurityMode::On, BOUNDARY_BEAN)?;

    assert_eq!(generated.len(), 2);

    for generated_type in &generated {
        assert_prints_as_oracle_in("tasks", generated_type)?;
    }

    Ok(())
}

#[test]
fn the_customizer_bean_prints_as_the_oracle_file_of_the_matchers_tree() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;
    let generated = security_types(&layout, SpringSecurityMode::OnWithMatchers, BOUNDARY_BEAN)?;

    for generated_type in &generated {
        assert_prints_as_oracle_in("spring-security-matchers", generated_type)?;
    }

    assert_eq!(generated.len(), 2);

    Ok(())
}

#[test]
fn no_security_class_is_written_when_spring_security_is_off() -> TestResult {
    let reference = reference()?;
    let layout = layout(&reference)?;

    assert_eq!(
        security_types(&layout, SpringSecurityMode::Off, BOUNDARY_BEAN)?,
        Vec::new()
    );

    Ok(())
}
