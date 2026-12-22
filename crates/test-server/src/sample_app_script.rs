//! The script a case loads so the sample app's hook doubles and handlers answer the case's way.
//!
//! The format is language-neutral JSON: the runner checks it and sends it as written.

use seampact_json::{JsonObject, JsonReadError, JsonValue};
use seampact_test_harness::{NamePattern, array_at, matching_at, object_at, status_at, string_at};

use crate::member_checks::refusal;

const SCRIPT_MEMBERS: [&str; 5] = ["decisions", "scopes", "answers", "holds", "hookFailures"];
const DECISION_MEMBERS: [&str; 3] = ["name", "purpose", "deny"];
const SCOPE_MEMBERS: [&str; 1] = ["deny"];
const DENIAL_MEMBERS: [&str; 2] = ["code", "params"];
const RESULT_ANSWER_MEMBERS: [&str; 4] = ["status", "body", "code", "params"];
const THROWING_ANSWER_MEMBERS: [&str; 1] = ["throws"];
/// Why the boundary asks the decide hook, as `RequirementRequest.purpose.kind` names it.
const DECIDE_PURPOSES: [&str; 3] = ["route", "field", "sortKey"];
const FAILING_HOOK_PREFIXES: [&str; 5] = [
    "authenticate",
    "decide",
    "decide-override",
    "resolve-scope",
    "input-rule",
];

const OPERATION_KEY: NamePattern = NamePattern {
    source: r"^[A-Za-z][A-Za-z0-9]*\.[A-Za-z][A-Za-z0-9]*$",
    matches: is_operation_key,
};
const FAILING_HOOK_NAME: NamePattern = NamePattern {
    source: "^(?:authenticate|decide|decide-override|resolve-scope|input-rule):[A-Za-z][A-Za-z0-9.]*$",
    matches: is_failing_hook_name,
};

fn is_word(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_alphabetic())
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn is_operation_key(text: &str) -> bool {
    text.split_once('.')
        .is_some_and(|(api, operation_id)| is_word(api) && is_word(operation_id))
}

fn is_failing_hook_name(text: &str) -> bool {
    text.split_once(':').is_some_and(|(prefix, name)| {
        FAILING_HOOK_PREFIXES.contains(&prefix)
            && name.starts_with(|first: char| first.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.')
    })
}

/// A checked script; the default is the empty one, which only resets the calls and log lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SampleAppScript(JsonObject);

impl SampleAppScript {
    /// The script as the control route receives it.
    #[must_use]
    pub fn to_json(&self) -> JsonValue {
        JsonValue::Object(self.0.clone())
    }

    /// The scripted answers by `<api>.<operationId>`, to change in place.
    pub(crate) fn answers_mut(&mut self) -> Option<&mut JsonObject> {
        match self.0.get_mut("answers") {
            Some(JsonValue::Object(answers)) => Some(answers),
            _ => None,
        }
    }

    pub(crate) fn read(value: Option<&JsonValue>, pointer: &str) -> Result<Self, JsonReadError> {
        let script = object_at(value, pointer, Some(&SCRIPT_MEMBERS))?;

        if let Some(decisions) = script.get("decisions") {
            check_decisions(decisions, &format!("{pointer}/decisions"))?;
        }

        if let Some(scopes) = script.get("scopes") {
            check_scopes(scopes, &format!("{pointer}/scopes"))?;
        }

        if let Some(answers) = script.get("answers") {
            check_answers(answers, &format!("{pointer}/answers"))?;
        }

        if let Some(holds) = script.get("holds") {
            check_holds(holds, &format!("{pointer}/holds"))?;
        }

        if let Some(failures) = script.get("hookFailures") {
            check_hook_failures(failures, &format!("{pointer}/hookFailures"))?;
        }

        Ok(Self(script.clone()))
    }
}

fn check_decisions(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    for (index, decision) in array_at(Some(value), pointer)?.iter().enumerate() {
        check_decision(decision, &format!("{pointer}/{index}"))?;
    }

    Ok(())
}

fn check_decision(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    let decision = object_at(Some(value), pointer, Some(&DECISION_MEMBERS))?;

    string_at(decision.get("name"), &format!("{pointer}/name"))?;

    if let Some(purpose) = decision.get("purpose") {
        let purpose_pointer = format!("{pointer}/purpose");
        let written = string_at(Some(purpose), &purpose_pointer)?;

        if !DECIDE_PURPOSES.contains(&written) {
            let reason = format!("the purpose is one of {}", DECIDE_PURPOSES.join(", "));

            return Err(refusal(&purpose_pointer, reason));
        }
    }

    check_denial(decision.get("deny"), &format!("{pointer}/deny"))
}

fn check_scopes(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    for (scope, entry) in object_at(Some(value), pointer, None)? {
        let scope_pointer = format!("{pointer}/{scope}");
        let scripted = object_at(Some(entry), &scope_pointer, Some(&SCOPE_MEMBERS))?;

        check_denial(scripted.get("deny"), &format!("{scope_pointer}/deny"))?;
    }

    Ok(())
}

fn check_denial(value: Option<&JsonValue>, pointer: &str) -> Result<(), JsonReadError> {
    let denial = object_at(value, pointer, Some(&DENIAL_MEMBERS))?;

    string_at(denial.get("code"), &format!("{pointer}/code"))?;

    Ok(())
}

fn check_answers(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    for (key, answer) in object_at(Some(value), pointer, None)? {
        let answer_pointer = format!("{pointer}/{key}");

        matching_at(Some(&JsonValue::text(key)), &answer_pointer, OPERATION_KEY)?;
        check_answer(answer, &answer_pointer)?;
    }

    Ok(())
}

fn check_answer(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    let is_throwing = matches!(value, JsonValue::Object(answer) if answer.contains_key("throws"));
    let members: &[&str] = if is_throwing {
        &THROWING_ANSWER_MEMBERS
    } else {
        &RESULT_ANSWER_MEMBERS
    };
    let answer = object_at(Some(value), pointer, Some(members))?;

    if is_throwing {
        string_at(answer.get("throws"), &format!("{pointer}/throws"))?;

        return Ok(());
    }

    status_at(answer.get("status"), &format!("{pointer}/status"))?;

    if let Some(code) = answer.get("code") {
        string_at(Some(code), &format!("{pointer}/code"))?;
    }

    Ok(())
}

fn check_holds(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    for (index, held) in array_at(Some(value), pointer)?.iter().enumerate() {
        matching_at(Some(held), &format!("{pointer}/{index}"), OPERATION_KEY)?;
    }

    Ok(())
}

fn check_hook_failures(value: &JsonValue, pointer: &str) -> Result<(), JsonReadError> {
    for (hook, message) in object_at(Some(value), pointer, None)? {
        let failure_pointer = format!("{pointer}/{hook}");

        matching_at(
            Some(&JsonValue::text(hook)),
            &failure_pointer,
            FAILING_HOOK_NAME,
        )?;
        string_at(Some(message), &failure_pointer)?;
    }

    Ok(())
}
