//! The transitional `inputRules` option of the Python targets: off by default, on with `true`,
//! and a value that is not a boolean refused by name and read as off.

use seampact_family_python::{INPUT_RULES_KEY, read_input_rules_option};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::server_forms::Refusals;
use seampact_target::TargetId;

fn read(members: &[(&str, JsonValue)]) -> (bool, Vec<(String, Option<String>)>) {
    let options = JsonObject::from_members(members.iter().cloned());
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let flag = read_input_rules_option(&options, &mut refusals);
    let found = refusals
        .into_refusals()
        .into_iter()
        .map(|refusal| (refusal.code, refusal.member))
        .collect();

    (flag, found)
}

#[test]
fn the_option_is_off_when_the_entry_does_not_write_it() {
    assert_eq!(read(&[]), (false, Vec::new()));
}

#[test]
fn true_turns_the_option_on_and_false_keeps_it_off() {
    assert_eq!(
        read(&[(INPUT_RULES_KEY, JsonValue::Bool(true))]),
        (true, Vec::new())
    );
    assert_eq!(
        read(&[(INPUT_RULES_KEY, JsonValue::Bool(false))]),
        (false, Vec::new())
    );
}

#[test]
fn a_value_that_is_not_a_boolean_is_refused_and_reads_as_off() {
    let (flag, refusals) = read(&[(INPUT_RULES_KEY, JsonValue::text("yes"))]);

    assert!(!flag);
    assert_eq!(
        refusals,
        vec![(
            "options.inputRules.invalid".to_owned(),
            Some("/options/inputRules".to_owned())
        )]
    );
}
