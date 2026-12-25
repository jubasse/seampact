//! The errors of the `validator` crate, at the pointers of the contract.

use std::borrow::Cow;
use std::collections::BTreeMap;

use seampact_runtime::{
    InputNames, RequestPart, Violation, WireFields, WireMember, WireShape, violations_from,
};
use validator::{Validate, ValidationError, ValidationErrors, ValidationErrorsKind};

static UPDATE_TASK: InputNames = InputNames::new(&[
    (RequestPart::Path, WireShape::Object(&PATH)),
    (RequestPart::Headers, WireShape::Object(&HEADERS)),
    (RequestPart::Body, WireShape::Object(&TASK)),
]);

static PATH: WireFields =
    WireFields::new(&[WireMember::new("task_id", "taskId", WireShape::Value)]);
static HEADERS: WireFields =
    WireFields::new(&[WireMember::new("if_match", "if-match", WireShape::Value)]);

/// A task holds tasks: its table names itself.
static TASK: WireFields = WireFields::new(&[
    WireMember::new("title", "title", WireShape::Value),
    WireMember::new("type_", "type", WireShape::Value),
    WireMember::new("owner", "taskOwner", WireShape::Object(&OWNER)),
    WireMember::new(
        "sub_tasks",
        "subTasks",
        WireShape::List(&WireShape::Object(&TASK)),
    ),
    WireMember::new(
        "grid",
        "a/b~c",
        WireShape::List(&WireShape::List(&WireShape::Object(&OWNER))),
    ),
    WireMember::new("labels", "labels", WireShape::Map),
]);
static OWNER: WireFields =
    WireFields::new(&[WireMember::new("title", "ownerTitle", WireShape::Value)]);

#[derive(Default, Validate)]
#[validate(schema(function = "whole_input", skip_on_field_errors = false))]
struct UpdateTaskRules {
    is_refused: bool,
    #[validate(nested)]
    path: PathRules,
    #[validate(nested)]
    headers: HeaderRules,
    #[validate(nested)]
    body: TaskRules,
}

#[derive(Default, Validate)]
struct PathRules {
    #[validate(length(max = 3, code = "shortId"))]
    task_id: String,
}

#[derive(Default, Validate)]
struct HeaderRules {
    #[validate(length(max = 3))]
    if_match: Option<String>,
}

#[derive(Default, Validate)]
#[validate(schema(function = "whole_task", skip_on_field_errors = false))]
struct TaskRules {
    #[validate(length(max = 3), custom(function = "not_loud"))]
    title: String,
    #[validate(length(max = 3))]
    type_: String,
    #[validate(nested)]
    owner: Option<OwnerRules>,
    #[validate(nested)]
    sub_tasks: Vec<TaskRules>,
    #[validate(nested)]
    grid: Vec<Vec<OwnerRules>>,
    #[validate(nested)]
    labels: BTreeMap<String, OwnerRules>,
    /// Not a field of the generated type.
    #[validate(nested)]
    computed: Option<OwnerRules>,
}

#[derive(Default, Validate)]
struct OwnerRules {
    #[validate(length(max = 3))]
    title: String,
}

fn whole_input(input: &UpdateTaskRules) -> Result<(), ValidationError> {
    if input.is_refused {
        return Err(ValidationError::new("wholeInput"));
    }

    Ok(())
}

fn whole_task(task: &TaskRules) -> Result<(), ValidationError> {
    if task.title == task.type_ && !task.title.is_empty() {
        return Err(ValidationError::new("distinct"));
    }

    Ok(())
}

fn not_loud(title: &str) -> Result<(), ValidationError> {
    if title.ends_with('!') {
        return Err(ValidationError::new("notLoud"));
    }

    Ok(())
}

fn long_owner() -> OwnerRules {
    OwnerRules {
        title: "too long".to_owned(),
    }
}

fn violations(rules: &UpdateTaskRules) -> Vec<Violation> {
    rules.validate().map_or_else(
        |errors| violations_from(&errors, &UPDATE_TASK),
        |()| Vec::new(),
    )
}

fn body_violations(body: TaskRules) -> Vec<Violation> {
    violations(&UpdateTaskRules {
        body,
        ..UpdateTaskRules::default()
    })
}

fn in_body(pointer: &str, rule: &'static str) -> Violation {
    Violation::new(RequestPart::Body, pointer, rule)
}

/// Errors of one field, as an app that writes `Validate` by hand gives them.
fn field_error(field: &'static str, code: &'static str) -> ValidationErrors {
    let mut errors = ValidationErrors::new();
    errors.add(field, ValidationError::new(code));

    errors
}

#[test]
fn an_accepted_input_has_no_violation() {
    assert_eq!(violations(&UpdateTaskRules::default()), []);
    assert_eq!(violations_from(&ValidationErrors::new(), &UPDATE_TASK), []);
}

#[test]
fn each_part_has_its_own_pointers() {
    let rules = UpdateTaskRules {
        path: PathRules {
            task_id: "too long".to_owned(),
        },
        headers: HeaderRules {
            if_match: Some("too long".to_owned()),
        },
        body: TaskRules {
            type_: "too long".to_owned(),
            ..TaskRules::default()
        },
        ..UpdateTaskRules::default()
    };

    assert_eq!(
        violations(&rules),
        [
            Violation::new(RequestPart::Path, "/taskId", "shortId"),
            Violation::new(RequestPart::Headers, "/if-match", "length"),
            in_body("/type", "length"),
        ]
    );
}

#[test]
fn the_same_field_name_in_two_types_keeps_each_type_s_wire_name() {
    let body = TaskRules {
        title: "too long".to_owned(),
        owner: Some(long_owner()),
        ..TaskRules::default()
    };

    assert_eq!(
        body_violations(body),
        [
            in_body("/title", "length"),
            in_body("/taskOwner/ownerTitle", "length"),
        ]
    );
}

#[test]
fn every_error_of_a_field_is_a_violation() {
    let body = TaskRules {
        title: "loud!".to_owned(),
        ..TaskRules::default()
    };

    assert_eq!(
        body_violations(body),
        [in_body("/title", "length"), in_body("/title", "notLoud")]
    );
}

#[test]
fn items_have_their_index_at_every_depth() {
    let deepest = TaskRules {
        title: "too long".to_owned(),
        ..TaskRules::default()
    };
    let body = TaskRules {
        sub_tasks: vec![
            TaskRules::default(),
            TaskRules {
                sub_tasks: vec![deepest],
                ..TaskRules::default()
            },
        ],
        grid: vec![Vec::new(), vec![OwnerRules::default(), long_owner()]],
        ..TaskRules::default()
    };

    assert_eq!(
        body_violations(body),
        [
            in_body("/subTasks/1/subTasks/0/title", "length"),
            in_body("/a~1b~0c/1/1/ownerTitle", "length"),
        ]
    );
}

#[test]
fn what_has_no_name_on_the_wire_points_at_its_nearest_parent() {
    let body = TaskRules {
        labels: BTreeMap::from([("secret".to_owned(), long_owner())]),
        sub_tasks: vec![TaskRules {
            computed: Some(long_owner()),
            ..TaskRules::default()
        }],
        ..TaskRules::default()
    };

    assert_eq!(
        body_violations(body),
        [
            in_body("/subTasks/0", "length"),
            in_body("/labels", "length"),
        ]
    );
}

#[test]
fn a_rule_on_a_whole_type_points_at_its_value() {
    let twins = || TaskRules {
        title: "a".to_owned(),
        type_: "a".to_owned(),
        ..TaskRules::default()
    };
    let body = TaskRules {
        sub_tasks: vec![twins()],
        ..twins()
    };

    assert_eq!(
        body_violations(body),
        [in_body("/subTasks/0", "distinct"), in_body("", "distinct")]
    );
}

#[test]
fn a_rule_on_the_whole_input_points_at_the_body_or_the_first_part() {
    static NO_BODY: InputNames = InputNames::new(&[
        (RequestPart::Query, WireShape::Object(&PATH)),
        (RequestPart::Headers, WireShape::Object(&HEADERS)),
    ]);
    let rules = UpdateTaskRules {
        is_refused: true,
        ..UpdateTaskRules::default()
    };
    let errors = rules.validate().unwrap_err();

    assert_eq!(
        violations_from(&errors, &UPDATE_TASK),
        [in_body("", "wholeInput")]
    );
    assert_eq!(
        violations_from(&errors, &NO_BODY),
        [Violation::new(RequestPart::Query, "", "wholeInput")]
    );
}

#[test]
fn a_part_the_operation_does_not_take_is_still_reported() {
    let errors = ValidationErrors::merge(Ok(()), "query", Err(field_error("page", "pages")));

    assert_eq!(
        violations_from(&errors.unwrap_err(), &UPDATE_TASK),
        [in_body("", "pages")]
    );
}

#[test]
fn unknown_fields_come_in_the_order_of_their_names() {
    let mut errors = ValidationErrors::new();

    for field in ["d", "b", "a", "e", "c"] {
        errors.add(field, ValidationError::new(field));
    }

    let rules: Vec<Cow<'static, str>> = violations_from(&errors, &UPDATE_TASK)
        .into_iter()
        .map(|violation| violation.rule)
        .collect();

    assert_eq!(rules, ["a", "b", "c", "d", "e"]);
}

#[test]
fn it_stops_at_the_hundred_a_reply_reports() {
    let long_titles =
        |count: usize| -> Vec<OwnerRules> { (0..count).map(|_| long_owner()).collect() };
    let body = TaskRules {
        grid: vec![long_titles(60), long_titles(60)],
        ..TaskRules::default()
    };
    let found = body_violations(body);

    assert_eq!(found.len(), 100);
    assert_eq!(
        found.last(),
        Some(&in_body("/a~1b~0c/1/39/ownerTitle", "length"))
    );

    let one_field = ValidationErrorsKind::Field(vec![ValidationError::new("again"); 150]);
    let errors = ValidationErrors(std::collections::HashMap::from([(
        Cow::Borrowed("body"),
        one_field,
    )]));

    assert_eq!(violations_from(&errors, &UPDATE_TASK).len(), 100);
}
