//! The readers a generated validation calls, on a request that breaks each rule once. The rules and their order are
//! those zod gives behind the Node servers, but for a text where a list goes: zod also counts its characters.

use std::error::Error;

use seampact_runtime::{
    BodyContract, BodyProofs, DecodedRequest, Field, Headers, InputObject, InputValue, Invalid,
    Issue, Issues, ParameterRule, PathSegment, PathTemplate, Pattern, RawBody, RequestContract,
    RequestPart, ScalarDecoding, WireDecoding, is_uuid,
};
use serde_json::{Value, json};

const LIMIT_BYTES: usize = 1024 * 1024;
const MOST_ISSUES: usize = 100;

const CONTRACT: RequestContract = RequestContract::new(PathTemplate::new(&[
    PathSegment::Literal("tasks"),
    PathSegment::Parameter(ParameterRule::new(
        "taskId",
        WireDecoding::One(ScalarDecoding::Text),
    )),
]))
.with_query(&[ParameterRule::new(
    "limit",
    WireDecoding::One(ScalarDecoding::Number),
)])
.with_headers(&[ParameterRule::new(
    "x-attempt",
    WireDecoding::One(ScalarDecoding::Number),
)])
.with_body(BodyContract::new(
    "application/json",
    LIMIT_BYTES,
    RawBody::Dropped,
));

#[derive(Debug, PartialEq)]
struct Task {
    title: String,
    note: Field<String>,
    size: Option<i64>,
    tags: Vec<String>,
}

fn title(value: &InputValue<'_>, issues: &mut Issues) -> Result<String, Invalid> {
    let text = value.text(issues)?;

    value.check(text.chars().count() >= 2, "minLength", issues);

    Ok(text.to_owned())
}

fn integer(value: &InputValue<'_>, issues: &mut Issues) -> Result<i64, Invalid> {
    value.integer(issues)
}

fn size(value: &InputValue<'_>, issues: &mut Issues) -> Result<i64, Invalid> {
    let number = value.integer(issues)?;

    value.check(number <= 10, "maximum", issues);

    Ok(number)
}

fn even(value: &InputValue<'_>, issues: &mut Issues) -> Result<i64, Invalid> {
    let number = value.integer(issues)?;

    value.check_step(number % 2 == 0, issues);

    Ok(number)
}

fn task(value: &InputValue<'_>, issues: &mut Issues) -> Result<Task, Invalid> {
    let object = value.object(issues)?;
    let title_value = object.required("title", issues, title);
    let note = object.optional_nullable("note", issues, title);
    let size = object.optional("size", issues, size);
    let tags = object.required("tags", issues, |value, issues| {
        value.list(1..=3, issues, title)
    });

    object.refuse_unknown_members(&["title", "note", "size", "tags"], issues);

    Ok(Task {
        title: title_value?,
        note: note?,
        size: size?,
        tags: tags?,
    })
}

fn request(
    target: (&str, &str),
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<DecodedRequest, Box<dyn Error>> {
    let headers: Headers = headers.iter().copied().collect();

    Ok(CONTRACT
        .open(target.0, target.1, &headers)?
        .decode_body(body)?)
}

fn read_body<T>(
    body: &[u8],
    read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
) -> Result<Result<T, Issues>, Box<dyn Error>> {
    let json_headers = [("content-type", "application/json")];
    let headers = if body.is_empty() {
        &[][..]
    } else {
        &json_headers[..]
    };
    let request = request(("/tasks/1", ""), headers, body)?;
    let mut issues = Issues::new();
    let converted = read(&InputValue::body(&request), &mut issues);

    Ok(issues.into_result(converted))
}

fn issues_of(found: &[(&str, &'static str)]) -> Issues {
    let mut issues = Issues::new();

    for (pointer, rule) in found {
        issues.push(Issue::new(RequestPart::Body, *pointer, *rule));
    }

    issues
}

#[track_caller]
fn assert_issues<T: PartialEq + std::fmt::Debug>(
    body: &Value,
    read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    expected: &[(&str, &'static str)],
) {
    let result = read_body(body.to_string().as_bytes(), read).map_err(|error| error.to_string());

    assert_eq!(result, Ok(Err(issues_of(expected))), "body {body}");
}

#[test]
fn a_valid_body_is_converted() -> Result<(), Box<dyn Error>> {
    let body = br#"{"title": "Paint", "note": null, "size": 1.0e1, "tags": ["ab"]}"#;
    let expected = Task {
        title: "Paint".to_owned(),
        note: Field::Null,
        size: Some(10),
        tags: vec!["ab".to_owned()],
    };

    assert_eq!(read_body(body, task)?, Ok(expected));

    let body = br#"{"title": "Paint", "tags": ["ab"]}"#;
    let expected = Task {
        title: "Paint".to_owned(),
        note: Field::Absent,
        size: None,
        tags: vec!["ab".to_owned()],
    };

    assert_eq!(read_body(body, task)?, Ok(expected));

    Ok(())
}

#[test]
fn every_broken_rule_is_reported_in_the_order_of_the_contract() {
    assert_issues(
        &json!({"title": "a", "note": 1, "size": 1.5, "tags": ["ab", 2, "c"], "a/b~c": 1}),
        task,
        &[
            ("/title", "minLength"),
            ("/note", "type"),
            ("/size", "type"),
            ("/tags/1", "type"),
            ("/tags/2", "minLength"),
            ("/a~1b~0c", "unknownKeys"),
        ],
    );
    assert_issues(
        &json!({}),
        task,
        &[("/title", "required"), ("/tags", "required")],
    );
    assert_issues(
        &json!({"title": null, "size": null, "tags": null}),
        task,
        &[("/title", "type"), ("/size", "type"), ("/tags", "type")],
    );
    assert_issues(&json!([]), task, &[("", "type")]);
    assert_issues(&json!(null), task, &[("", "type")]);
}

#[test]
fn an_absent_body_is_required() -> Result<(), Box<dyn Error>> {
    assert_eq!(read_body(b"", task)?, Err(issues_of(&[("", "required")])));

    Ok(())
}

#[test]
fn a_list_that_is_too_long_is_not_read() {
    let list = |value: &InputValue<'_>, issues: &mut Issues| value.list(2..=3, issues, title);

    assert_issues(&json!([1, 2, 3, 4]), list, &[("", "maxItems")]);
    assert_issues(&json!([1]), list, &[("/0", "type"), ("", "minItems")]);
    assert_issues(&json!("ab"), list, &[("", "type")]);
}

#[test]
fn an_integer_is_read_however_it_is_written_up_to_the_safe_range() -> Result<(), Box<dyn Error>> {
    let cases = [
        ("1.0", 1),
        ("-0", 0),
        ("-0.0", 0),
        ("9007199254740991", 9_007_199_254_740_991),
        ("-9007199254740991", -9_007_199_254_740_991),
    ];

    for (body, expected) in cases {
        let read = read_body(body.as_bytes(), integer)?;

        assert_eq!(read, Ok(expected), "body {body}");
    }

    assert_eq!(
        read_body(b"25e-1", integer)?,
        Err(issues_of(&[("", "type")]))
    );

    Ok(())
}

#[test]
fn an_integer_past_the_safe_range_breaks_a_bound() {
    let cases = [
        (json!(9_007_199_254_740_992_i64), "maximum"),
        (json!(u64::MAX), "maximum"),
        (json!(1e300), "maximum"),
        (json!(i64::MIN), "minimum"),
        (json!(-1e300), "minimum"),
        (json!(0.5), "type"),
        (json!("1"), "type"),
    ];

    for (body, rule) in cases {
        assert_issues(&body, integer, &[("", rule)]);
    }

    // The bound of the contract is checked all the same.
    assert_issues(&json!(1e300), size, &[("", "maximum"), ("", "maximum")]);
    // A step is not: the number read stands in for the one sent.
    assert_issues(&json!(1e300), even, &[("", "maximum")]);
    assert_issues(&json!(3), even, &[("", "multipleOf")]);
}

#[test]
fn an_enum_reads_the_texts_it_declares() -> Result<(), Box<dyn Error>> {
    let read = |value: &InputValue<'_>, issues: &mut Issues| {
        value.one_of(issues, |text| (text == "open").then_some(1))
    };

    assert_eq!(read_body(br#""open""#, read)?, Ok(1));
    assert_eq!(read_body(b"", read)?, Err(issues_of(&[("", "required")])));
    assert_issues(&json!("closed"), read, &[("", "enum")]);
    assert_issues(&json!(1), read, &[("", "enum")]);

    Ok(())
}

#[test]
fn a_value_of_any_type_refuses_null_unless_it_may_be() -> Result<(), Box<dyn Error>> {
    let any = |value: &InputValue<'_>, issues: &mut Issues| value.json(issues).cloned();
    let nullable =
        |value: &InputValue<'_>, issues: &mut Issues| value.json_or_null(issues).cloned();

    assert_eq!(read_body(b"[1]", any)?, Ok(json!([1])));
    assert_eq!(read_body(b"null", nullable)?, Ok(Value::Null));
    assert_issues(&json!(null), any, &[("", "type")]);
    assert_eq!(
        read_body(b"", nullable)?,
        Err(issues_of(&[("", "required")]))
    );

    let text = |value: &InputValue<'_>, issues: &mut Issues| value.nullable(issues, title);

    assert_eq!(read_body(b"null", text)?, Ok(None));
    assert_eq!(read_body(br#""ab""#, text)?, Ok(Some("ab".to_owned())));

    Ok(())
}

fn check_proof(object: &InputObject<'_>, issues: &mut Issues) {
    let _ = object.required("proof", issues, title);
}

#[test]
fn a_proof_is_checked_after_the_members_of_the_schema_and_before_the_unknown_ones()
-> Result<(), Box<dyn Error>> {
    let read = |value: &InputValue<'_>, issues: &mut Issues| {
        let proofs = BodyProofs::new(&["proof"], check_proof);

        value.with_proofs(&proofs).read(issues, task)
    };

    let body = br#"{"proof": "ab", "title": "Paint", "tags": ["ab"]}"#;

    assert!(read_body(body, read)?.is_ok());
    assert_issues(
        &json!({"other": 1, "proof": "a", "title": "P", "tags": ["ab"]}),
        read,
        &[
            ("/title", "minLength"),
            ("/proof", "minLength"),
            ("/other", "unknownKeys"),
        ],
    );
    assert_issues(
        &json!({"title": "Paint", "tags": ["ab"]}),
        read,
        &[("/proof", "required")],
    );
    assert_issues(&json!([]), read, &[("", "type")]);

    Ok(())
}

#[test]
fn a_union_reads_the_variant_its_tag_tells() -> Result<(), Box<dyn Error>> {
    let read = |value: &InputValue<'_>, issues: &mut Issues| match value.tag("kind", issues)? {
        "task" => {
            let proofs = BodyProofs::new(&["proof"], check_proof);

            task(&value.with_proofs(&proofs).tagged_by("kind"), issues)
        }
        _ => Err(value.refuse_tag("kind", issues)),
    };
    let body = br#"{"kind": "task", "proof": "ab", "title": "Paint", "tags": ["ab"]}"#;

    assert!(read_body(body, read)?.is_ok());
    assert_issues(&json!({"kind": "other"}), read, &[("/kind", "oneOf")]);
    assert_issues(&json!({"kind": 1}), read, &[("/kind", "oneOf")]);
    assert_issues(&json!({}), read, &[("/kind", "oneOf")]);
    assert_issues(&json!([]), read, &[("", "type")]);
    assert_issues(
        &json!({"kind": "task", "proof": "ab", "title": "Paint", "tags": ["ab"], "other": 1}),
        read,
        &[("/other", "unknownKeys")],
    );

    Ok(())
}

#[test]
fn a_pattern_is_found_anywhere_in_a_text_unless_it_is_anchored() {
    static ANCHORED: Pattern = Pattern::new("^a+$");
    static BROKEN: Pattern = Pattern::new("(");

    assert!(Pattern::new("a+").is_match("baab"));
    assert!(ANCHORED.is_match("aa") && !ANCHORED.is_match("baab"));
    assert!(!BROKEN.is_match("(") && !BROKEN.is_match(""));
}

#[test]
fn an_issue_names_its_part_of_the_request() -> Result<(), Box<dyn Error>> {
    let request = request(
        ("/tasks/1", "limit=ten&other=1"),
        &[("x-attempt", "-")],
        b"",
    )?;
    let mut issues = Issues::new();
    let task_id = InputObject::path(&request).required("taskId", &mut issues, |value, issues| {
        let text = value.text(issues)?;

        value.check(is_uuid(text), "format", issues);

        Ok(text.to_owned())
    });
    let query = InputObject::query(&request);
    let limit = query.optional("limit", &mut issues, integer);

    query.refuse_unknown_members(&["limit"], &mut issues);

    let attempt = InputObject::headers(&request).required("x-attempt", &mut issues, integer);
    let mut expected = Issues::new();

    for (part, pointer, rule) in [
        (RequestPart::Path, "/taskId", "format"),
        (RequestPart::Query, "/limit", "type"),
        (RequestPart::Query, "/other", "unknownKeys"),
        (RequestPart::Headers, "/x-attempt", "type"),
    ] {
        expected.push(Issue::new(part, pointer, rule));
    }

    assert_eq!(task_id.as_deref(), Ok("1"));
    assert!(limit.is_err() && attempt.is_err());
    assert_eq!(issues.into_result(task_id), Err(expected));

    Ok(())
}

#[test]
fn two_cursors_sent_together_are_refused_at_the_second() -> Result<(), Box<dyn Error>> {
    let refused = |query: &str| -> Result<Issues, Box<dyn Error>> {
        let request = request(("/tasks/1", query), &[], b"")?;
        let mut issues = Issues::new();

        InputObject::query(&request).refuse_both_cursors("after", "before", &mut issues);

        Ok(issues)
    };
    let expected = Issue::new(RequestPart::Query, "/before", "exclusiveCursors");

    assert_eq!(refused("after=a&before=b")?, Issues::from(expected));
    assert!(refused("after=a")?.is_empty() && refused("before=b")?.is_empty());

    Ok(())
}

#[test]
fn nothing_is_read_once_the_list_is_full() -> Result<(), Box<dyn Error>> {
    let mut read_count = 0;
    let body = json!(vec![1; 5000]).to_string();
    let result = read_body(body.as_bytes(), |value, issues| {
        value.list(.., issues, |item, issues| {
            read_count += 1;

            title(item, issues)
        })
    })?;

    assert!(result.is_err());
    assert_eq!(read_count, MOST_ISSUES);

    Ok(())
}
