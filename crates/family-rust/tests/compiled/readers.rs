// Runs the generated readers of the agreement contract. A test module of `validate` holds this file, since the
// readers are private to the module of the api.

use ::seampact_runtime::{
    BodyContract, Headers, InputValue, Invalid, Issue, Issues, PathSegment, PathTemplate, RawBody,
    RequestContract, RequestPart,
};

use super::schemas;

const CONTRACT: RequestContract = RequestContract::new(PathTemplate::new(&[PathSegment::Literal(
    "rows",
)]))
.with_body(BodyContract::new(
    "application/json",
    1024 * 1024,
    RawBody::Dropped,
));

type Reader<T> = fn(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>;

/// What the server makes of a body: it converts it, refuses what it breaks, or cannot decode it at all.
#[derive(Debug, PartialEq)]
enum Answer {
    Converted,
    Refused(Issues),
    Undecoded,
}

fn answer<T>(body: &str, read: Reader<T>) -> Answer {
    let headers: Headers = [("content-type", "application/json")]
        .into_iter()
        .collect();
    let decoded = CONTRACT
        .open("/rows", "", &headers)
        .and_then(|head| head.decode_body(body.as_bytes()));
    let Ok(request) = decoded else {
        return Answer::Undecoded;
    };
    let mut issues = Issues::new();
    let converted = read(&InputValue::body(&request), &mut issues);

    match issues.into_result(converted) {
        Ok(_) => Answer::Converted,
        Err(issues) => Answer::Refused(issues),
    }
}

#[track_caller]
fn assert_refused<T>(body: &str, read: Reader<T>, expected: &[(&str, &'static str)]) {
    let mut issues = Issues::new();

    for (pointer, rule) in expected {
        issues.push(Issue::new(RequestPart::Body, *pointer, *rule));
    }

    assert_eq!(answer(body, read), Answer::Refused(issues), "body {body}");
}

/// The deepest nesting of arrays and objects a body may have.
const DEEPEST_BODY: usize = 64;
/// Half the stack of a worker thread of tokio, which leaves the rest to the app and its framework.
const READING_STACK: usize = 1024 * 1024;

/// Decodes, reads and drops a body on a thread with that stack.
fn answer_within_the_reading_stack<T: 'static>(body: String, read: Reader<T>) -> Answer {
    std::thread::Builder::new()
        .stack_size(READING_STACK)
        .spawn(move || answer(&body, read))
        .unwrap()
        .join()
        .unwrap()
}

/// `levels` nested values: each `opening` holds the next one, and `innermost` is the last.
fn nested(levels: usize, opening: &str, innermost: &str, closing: &str) -> String {
    let openings = opening.repeat(levels - 1);
    let closings = closing.repeat(levels - 1);

    format!("{openings}{innermost}{closings}")
}

#[test]
fn the_deepest_body_of_a_wide_recursive_member_is_read_within_a_megabyte() {
    let read = schemas::Deep::from_input;
    let deepest = nested(DEEPEST_BODY, r#"{"next":"#, "{}", "}");
    let too_deep = nested(DEEPEST_BODY + 1, r#"{"next":"#, "{}", "}");

    assert_eq!(
        answer_within_the_reading_stack(deepest, read),
        Answer::Converted
    );
    assert_eq!(
        answer_within_the_reading_stack(too_deep, read),
        Answer::Undecoded
    );
}

#[test]
fn the_deepest_body_of_a_wide_list_of_itself_is_read_within_a_megabyte() {
    let read = schemas::Deep::from_input;
    // An object and its list are two levels.
    let deepest = nested(DEEPEST_BODY / 2, r#"{"kids":["#, r#"{"kids":[]}"#, "]}");
    let too_deep = nested(DEEPEST_BODY / 2, r#"{"kids":["#, r#"{"kids":[{}]}"#, "]}");

    assert_eq!(
        answer_within_the_reading_stack(deepest, read),
        Answer::Converted
    );
    assert_eq!(
        answer_within_the_reading_stack(too_deep, read),
        Answer::Undecoded
    );
}

#[test]
fn the_deepest_body_of_a_union_of_wide_variants_is_read_within_a_megabyte() {
    let read = schemas::DeepNotice::from_input;

    for tag in ["one", "two", "three"] {
        let opening = format!(r#"{{"kind":"{tag}","next":"#);
        let innermost = format!(r#"{{"kind":"{tag}"}}"#);
        let deepest = nested(DEEPEST_BODY, &opening, &innermost, "}");
        let too_deep = nested(DEEPEST_BODY + 1, &opening, &innermost, "}");

        assert_eq!(
            answer_within_the_reading_stack(deepest, read),
            Answer::Converted,
            "variant {tag}"
        );
        assert_eq!(
            answer_within_the_reading_stack(too_deep, read),
            Answer::Undecoded,
            "variant {tag}"
        );
    }
}

// The expected rules and pointers are those zod 4.6.7 and `inputIssues` of the Node servers gave for the same
// bodies; the union of `Notice`, which the Node validators do not write, was read by a discriminated union of zod.
// Those of `Edges` alone follow the same rules without such a run.
#[test]
fn a_list_and_its_items_are_checked_as_behind_node() {
    let listed = schemas::Listed::from_input;

    assert_refused("{}", listed, &[("/names", "required")]);
    assert_refused(r#"{"names":1}"#, listed, &[("/names", "type")]);
    assert_refused(r#"{"names":["ab"]}"#, listed, &[("/names", "minItems")]);
    assert_refused(
        r#"{"names":["ab","cd","ef","gh"]}"#,
        listed,
        &[("/names", "maxItems")],
    );
    assert_refused(
        r#"{"names":["ab","c"]}"#,
        listed,
        &[("/names/1", "minLength")],
    );
}

#[test]
fn a_nested_value_is_named_by_its_pointer_as_behind_node() {
    let listed = schemas::Listed::from_input;

    assert_refused(
        r#"{"names":["ab","cd"],"id":"nope","code":"A1"}"#,
        listed,
        &[("/id", "format"), ("/code", "pattern")],
    );
    assert_refused(
        r#"{"names":["ab","cd"],"child":{"name":1}}"#,
        listed,
        &[("/child/name", "type")],
    );
    assert_refused(
        r#"{"names":["ab","cd"],"children":[{"name":"a"},{}]}"#,
        listed,
        &[("/children/1/name", "required")],
    );
    assert_refused(
        r#"{"names":["ab","cd"],"extra":1}"#,
        listed,
        &[("/extra", "unknownKeys")],
    );
}

#[test]
fn issues_come_in_the_order_of_node() {
    assert_refused(
        r#"{"code":"1","zz":1,"names":["a"]}"#,
        schemas::Listed::from_input,
        &[
            ("/names/0", "minLength"),
            ("/names", "minItems"),
            ("/code", "pattern"),
            ("/zz", "unknownKeys"),
        ],
    );
    assert_refused(
        r#"{"left":"x"}"#,
        schemas::Point::from_input,
        &[("/left", "type"), ("/top", "required")],
    );
}

#[test]
fn a_broken_scalar_rule_is_named_as_behind_node() {
    assert_refused(
        r#"{"label":"abcd"}"#,
        schemas::Labelled::from_input,
        &[("/label", "maxLength")],
    );
    assert_refused(
        r#"{"value":-1}"#,
        schemas::Percent::from_input,
        &[("/value", "minimum")],
    );
    assert_refused(
        r#"{"value":101}"#,
        schemas::Percent::from_input,
        &[("/value", "maximum")],
    );
    assert_refused(
        r#"{"aboveZero":0,"belowHundred":100,"step":7}"#,
        schemas::Bounds::from_input,
        &[
            ("/aboveZero", "exclusiveMinimum"),
            ("/belowHundred", "exclusiveMaximum"),
            ("/step", "multipleOf"),
        ],
    );
    assert_refused(
        r#"{"role":"admin"}"#,
        schemas::Member::from_input,
        &[("/role", "enum")],
    );
    assert_refused("[1]", schemas::Point::from_input, &[("", "type")]);
}

#[test]
fn an_integer_past_the_safe_range_breaks_its_bound_and_no_step() {
    assert_refused(
        r#"{"step":9007199254740992}"#,
        schemas::Bounds::from_input,
        &[("/step", "maximum")],
    );
    assert_refused(
        r#"{"step":-9007199254740992}"#,
        schemas::Bounds::from_input,
        &[("/step", "minimum")],
    );
}

#[test]
fn a_bound_between_integers_and_a_step_past_them_keep_the_same_integers() {
    let edges = schemas::Edges::from_input;

    assert_eq!(
        answer(
            r#"{"atLeastHalf":1,"atMostLessHalf":-1,"step":0,"grid":[["a"],[]]}"#,
            edges
        ),
        Answer::Converted
    );
    assert_refused(
        r#"{"atLeastHalf":0,"atMostLessHalf":0,"step":5}"#,
        edges,
        &[
            ("/atLeastHalf", "minimum"),
            ("/atMostLessHalf", "maximum"),
            ("/step", "multipleOf"),
        ],
    );
}

#[test]
fn a_list_in_a_list_and_a_member_named_like_a_local_are_read() {
    let edges = schemas::Edges::from_input;

    assert_eq!(
        answer(r#"{"value":"a","issues":"b","object":"c"}"#, edges),
        Answer::Converted
    );
    assert_refused(
        r#"{"grid":[["a"],["b",""]],"value":"","issues":1,"object":""}"#,
        edges,
        &[
            ("/grid/1/1", "minLength"),
            ("/value", "minLength"),
            ("/issues", "type"),
            ("/object", "minLength"),
        ],
    );
}

#[test]
fn a_member_named_like_a_function_a_reader_calls_is_read() {
    let edges = schemas::Edges::from_input;

    assert_eq!(
        answer(
            r#"{"isUuid":true,"isDateTime":true,"buildValue":true,"owner":"00000000-0000-4000-8000-000000000000","since":"2026-01-01T00:00:00Z"}"#,
            edges
        ),
        Answer::Converted
    );
    assert_refused(
        r#"{"isUuid":1,"owner":"nope","since":"nope"}"#,
        edges,
        &[
            ("/isUuid", "type"),
            ("/owner", "format"),
            ("/since", "format"),
        ],
    );
}

#[test]
fn the_rules_on_the_text_of_a_date_time_are_checked() {
    let edges = schemas::Edges::from_input;

    assert_eq!(
        answer(r#"{"until":"2026-01-01T00:00:00Z"}"#, edges),
        Answer::Converted
    );
    assert_refused(
        r#"{"until":"2026-01-01T00:00:00.5+01:00"}"#,
        edges,
        &[("/until", "maxLength"), ("/until", "pattern")],
    );
    assert_refused(
        r#"{"until":"nope"}"#,
        edges,
        &[("/until", "format"), ("/until", "pattern")],
    );
}

#[test]
fn a_union_without_a_known_tag_is_refused_at_its_tag_as_behind_node() {
    let notice = schemas::Notice::from_input;

    assert_refused(r#"{"taskId":"x"}"#, notice, &[("/kind", "oneOf")]);
    assert_refused(r#"{"kind":"archived"}"#, notice, &[("/kind", "oneOf")]);
    assert_refused(r#"{"kind":1}"#, notice, &[("/kind", "oneOf")]);
}
