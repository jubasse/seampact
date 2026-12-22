//! The placeholders of a case.
#![allow(
    clippy::unwrap_used,
    reason = "a helper fails the test as the test would"
)]

use seampact_json::JsonValue;
use seampact_test_harness::{Placeholders, is_whole_placeholder};

fn value(text: &str) -> JsonValue {
    serde_json::from_str(text).unwrap()
}

fn scope(variables: &[(&str, &str)]) -> Placeholders {
    Placeholders::new(
        variables
            .iter()
            .map(|(name, text)| ((*name).to_owned(), value(text))),
    )
}

#[test]
fn a_filler_has_the_given_length_and_a_deadline_is_before_now() {
    let mut placeholders = scope(&[]);

    let deadline = placeholders.fill_text("{{deadline:-86400000}}").unwrap();
    let filler = placeholders.fill(&value(r#""{{filler:5}}""#)).unwrap();

    assert_eq!(filler, value(r#""aaaaa""#));
    assert_eq!(deadline.len(), "2026-01-01T00:00:00.000Z".len());
    assert!(
        deadline < placeholders.fill_text("{{deadline:0}}").unwrap(),
        "deadline {deadline}"
    );
}

#[test]
fn a_refusal_names_what_the_placeholder_needs() {
    let cases = [
        ("{{filler:many}}", "whole number of characters"),
        ("{{filler:999999999999}}", "at most 536870888 characters"),
        ("{{deadline:1.5}}", "whole number of milliseconds"),
        ("{{deadline:999999999999999999}}", "year from 0000 to 9999"),
        (
            "{{nobody}}",
            "no value for '{{nobody}}'; known names: a, b, and the generators uuid:<label>, \
             deadline:<ms>, filler:<length>",
        ),
    ];

    for (text, expected) in cases {
        let error = scope(&[("b", "1"), ("a", "2")])
            .fill_text(text)
            .unwrap_err()
            .to_string();

        assert!(error.contains(expected), "input {text}: {error}");
    }
}

#[test]
fn a_whole_placeholder_takes_the_json_value_and_a_part_takes_its_text() {
    let variables = [("who", r#""Ada""#), ("tags", r#"{"z":[1.0,-0],"a":null}"#)];
    let template = value(r#"{"{{who}}":["{{ tags }}","for {{who}}: {{tags}}","{{{who}}","{{}}"]}"#);

    let filled = scope(&variables).fill(&template).unwrap();

    assert_eq!(
        filled,
        value(
            r#"{"{{who}}":[{"z":[1.0,-0],"a":null},"for Ada: {\"z\":[1,0],\"a\":null}","{Ada","{{}}"]}"#
        )
    );
}

#[test]
fn a_uuid_is_one_value_per_label_and_a_capture_wins() {
    let mut placeholders = scope(&[("id", r#""seed""#)]);

    let key = placeholders.fill_text("{{uuid:key}}").unwrap();
    let again = placeholders.fill_text("{{uuid:key}}").unwrap();
    let other = placeholders.fill_text("{{uuid:other}}").unwrap();
    placeholders.capture("id".to_owned(), value("7"));

    assert_eq!(key, again);
    assert_ne!(key, other);
    assert_eq!(
        placeholders.fill(&value(r#""{{id}}""#)).unwrap(),
        value("7")
    );

    let groups: Vec<usize> = key.split('-').map(str::len).collect();
    assert_eq!(groups, [8, 4, 4, 4, 12], "uuid {key}");
    assert_eq!(key.chars().nth(14), Some('4'), "uuid {key}");
    assert!(
        matches!(key.chars().nth(19), Some('8' | '9' | 'a' | 'b')),
        "uuid {key}"
    );
}

#[test]
fn a_text_is_whole_only_when_one_placeholder_covers_it() {
    let cases = [
        ("{{path}}", true),
        ("{{path}}/x", false),
        ("/{{path}}", false),
        ("{{a}}{{b}}", false),
        ("{{}}", false),
        ("path", false),
    ];

    for (text, expected) in cases {
        assert_eq!(is_whole_placeholder(text), expected, "input {text}");
    }
}
