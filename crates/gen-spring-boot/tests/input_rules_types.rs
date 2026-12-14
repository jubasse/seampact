//! The `inputRules` option writes one interface per operation with input, typed over its input
//! record, and the binding names it; left off, nothing of it is written.

use seampact_gen_spring_boot::SPRING_BOOT;
use seampact_json::JsonValue;
use seampact_target::{ArtefactSet, GenerateRequest, Generated, Generator, TargetFailure};
use seampact_target_testing::{TestResult, file_text, reference_ir};

const PACKAGE: &str = "com.example.api";
const RULES_PATH: &str = "com/example/api/CreateTaskInputRules.java";
const BINDING_PATH: &str = "com/example/api/spring/TasksSeampactBinding.java";

fn generated_with(input_rules: Option<JsonValue>) -> TestResult<Generated> {
    let ir = reference_ir("tasks")?;
    let mut members = vec![("package", JsonValue::text(PACKAGE))];

    members.extend(input_rules.map(|value| ("inputRules", value)));

    let options = JsonValue::object(members);
    let defaults = ArtefactSet::new(["bootCheck".to_owned(), "accessHooks".to_owned()]);
    let request = GenerateRequest::new(&ir)
        .with_options(Some(&options))
        .with_artefacts(&defaults);

    Ok(Generator::generate(&SPRING_BOOT, &request)?)
}

fn paths(generated: &Generated) -> Vec<&str> {
    generated
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect()
}

#[test]
fn left_off_the_target_writes_no_input_rules_interface_and_the_binding_names_none() -> TestResult {
    let generated = generated_with(None)?;

    assert!(
        paths(&generated)
            .iter()
            .all(|path| !path.ends_with("InputRules.java")),
        "{:?}",
        paths(&generated)
    );
    assert!(!file_text(&generated, BINDING_PATH)?.contains("inputRulesTypes"));

    Ok(())
}

#[test]
fn an_operation_with_input_gets_an_interface_typed_over_its_input_record() -> TestResult {
    let generated = generated_with(Some(JsonValue::Bool(true)))?;
    let text = file_text(&generated, RULES_PATH)?;

    assert!(
        text.contains("package com.example.api;"),
        "the interface sits beside the operation's input record: {text}"
    );
    assert!(
        text.contains(
            "public interface CreateTaskInputRules extends InputRules<CreateTaskInput> {"
        ),
        "{text}"
    );
    assert!(
        text.contains("import io.github.jubasse.seampact.springboot.runtime.InputRules;"),
        "{text}"
    );

    Ok(())
}

#[test]
fn the_binding_maps_each_operation_id_to_its_input_rules_interface() -> TestResult {
    let generated = generated_with(Some(JsonValue::Bool(true)))?;
    let binding = file_text(&generated, BINDING_PATH)?;

    assert!(
        binding.contains("public Map<String, Class<?>> inputRulesTypes()"),
        "{binding}"
    );
    assert!(
        binding.contains("Map.entry(\"createTask\", CreateTaskInputRules.class)"),
        "{binding}"
    );

    Ok(())
}

#[test]
fn an_operation_without_any_input_gets_no_interface() -> TestResult {
    let generated = generated_with(Some(JsonValue::Bool(true)))?;
    let rules: Vec<&str> = paths(&generated)
        .into_iter()
        .filter(|path| path.ends_with("InputRules.java"))
        .collect();
    let health = "com/example/api/GetHealthInputRules.java";

    assert!(!rules.is_empty(), "no interface was written");
    assert!(!rules.contains(&health), "{rules:?}");

    Ok(())
}

#[test]
fn a_value_that_is_not_a_flag_is_refused_by_name() {
    let outcome = generated_with(Some(JsonValue::text("yes")));
    let refused = outcome
        .as_ref()
        .err()
        .and_then(|error| error.downcast_ref::<TargetFailure>())
        .is_some_and(|failure| matches!(failure, TargetFailure::Refused(_)));

    assert!(
        refused,
        "{:?}",
        outcome.map(|generated| paths(&generated).len())
    );
}
