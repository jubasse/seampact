//! Step 10 of the check order: a member of a reply goes out only to a caller who has its right, decided in each object
//! that has the member.

use seampact_runtime::{
    BoxError, Decision, ErrorContract, Failure, Headers, JsonResponse, RestrictedBody,
};
use serde_json::{Value, json};

static FORBIDDEN: ErrorContract = ErrorContract::new("api.forbidden", 403, "forbidden");

/// The schema the pointers of the tests start at.
const SCHEMA: &str = "Task";

fn bytes_of(body: &RestrictedBody) -> Result<Value, BoxError> {
    let reply = JsonResponse::new(200, "application/json").reply(Headers::new(), "/", body)?;

    Ok(serde_json::from_slice(reply.body())?)
}

/// What is left of `body` once the member at `pointer` is denied in the objects whose `id` is `denied`, and the ids
/// asked for; an object without an id is not asked for.
fn projected(
    body: &Value,
    pointer: &str,
    denied: &[&str],
) -> Result<(Value, Vec<String>), BoxError> {
    settled(RestrictedBody::new(SCHEMA, body)?, pointer, denied)
}

fn settled(
    mut restricted: RestrictedBody,
    pointer: &str,
    denied: &[&str],
) -> Result<(Value, Vec<String>), BoxError> {
    let mut asked = Vec::new();

    for holder in restricted.holders(SCHEMA, pointer) {
        let Some(id) = restricted.subject(&holder, "id").map(str::to_owned) else {
            restricted.hide(&holder);

            continue;
        };

        let decision = if denied.contains(&id.as_str()) {
            Decision::Deny(Failure::declared(&FORBIDDEN))
        } else {
            Decision::Allow
        };

        restricted.settle(&holder, decision)?;
        asked.push(id);
    }

    Ok((bytes_of(&restricted)?, asked))
}

#[test]
fn a_denied_member_is_absent_and_the_others_stay() -> Result<(), BoxError> {
    let task = json!({ "id": "a", "title": "Tea", "effort": 3, "nested": { "effort": 4 } });

    assert_eq!(
        projected(&task, "/effort", &[])?,
        (task.clone(), vec!["a".to_owned()])
    );
    assert_eq!(
        projected(&task, "/effort", &["a"])?,
        (
            json!({ "id": "a", "title": "Tea", "nested": { "effort": 4 } }),
            vec!["a".to_owned()]
        )
    );

    Ok(())
}

#[test]
fn only_an_object_that_has_the_member_is_asked_for() -> Result<(), BoxError> {
    let without = json!({ "id": "a", "title": "Tea" });
    let with_null = json!({ "id": "a", "effort": null });

    assert_eq!(projected(&without, "/effort", &["a"])?, (without, vec![]));
    assert_eq!(
        projected(&with_null, "/effort", &["a"])?,
        (json!({ "id": "a" }), vec!["a".to_owned()])
    );

    for body in [json!(null), json!("effort"), json!(3), json!([])] {
        assert_eq!(projected(&body, "/effort", &[])?, (body, vec![]));
    }

    Ok(())
}

#[test]
fn a_member_is_decided_in_each_item_of_a_list_and_each_value_of_a_map() -> Result<(), BoxError> {
    let items = json!([{ "id": "a", "effort": 1 }, { "id": "b", "effort": 2 }, { "id": "c" }]);
    let kept = json!([{ "id": "a", "effort": 1 }, { "id": "b" }, { "id": "c" }]);
    let asked = vec!["a".to_owned(), "b".to_owned()];

    for (body, pointer, expected) in [
        (items.clone(), "/effort", kept.clone()),
        (
            json!([{ "x": items[0], "y": items[1] }]),
            "/*/effort",
            json!([{ "x": kept[0], "y": kept[1] }]),
        ),
        (json!([items]), "/effort", json!([kept])),
        (
            json!({ "items": items, "effort": 9 }),
            "/items/*/effort",
            json!({ "items": kept, "effort": 9 }),
        ),
        (
            json!({ "x/y~": items[0], "z": items[1] }),
            "/*/effort",
            json!({ "x/y~": kept[0], "z": kept[1] }),
        ),
    ] {
        assert_eq!(
            projected(&body, pointer, &["b"])?,
            (expected, asked.clone()),
            "{pointer} in {body}"
        );
    }

    Ok(())
}

#[test]
fn a_member_is_decided_in_each_value_of_a_table() -> Result<(), BoxError> {
    let table = json!({ "effort": { "id": "a", "effort": 1 }, "x/y~": { "id": "b", "effort": 2 } });
    let asked = vec!["a".to_owned(), "b".to_owned()];

    assert_eq!(
        settled(RestrictedBody::table(SCHEMA, &table)?, "/effort", &["b"])?,
        (
            json!({ "effort": { "id": "a", "effort": 1 }, "x/y~": { "id": "b" } }),
            asked
        )
    );

    Ok(())
}

#[test]
fn a_body_of_another_schema_has_no_holder() -> Result<(), BoxError> {
    let task = json!({ "id": "a", "effort": 1 });

    for body in [
        RestrictedBody::new("Summary", &task)?,
        RestrictedBody::table("Summary", &json!({ "a": task }))?,
        RestrictedBody::unrestricted(&task)?,
    ] {
        assert_eq!(body.holders(SCHEMA, "/effort").len(), 0);
    }

    Ok(())
}

#[test]
fn an_escaped_name_and_a_last_star_are_names_of_members() -> Result<(), BoxError> {
    let body = json!({ "in/out~": { "id": "a", "*": 1, "~1": 2 } });

    assert_eq!(
        projected(&body, "/in~1out~0/*", &["a"])?.0,
        json!({ "in/out~": { "id": "a", "~1": 2 } })
    );
    assert_eq!(
        projected(&body, "/in~1out~0/~01", &["a"])?.0,
        json!({ "in/out~": { "id": "a", "*": 1 } })
    );

    Ok(())
}

#[test]
fn a_member_whose_object_has_no_text_id_is_absent_without_a_question() -> Result<(), BoxError> {
    let body = json!([{ "effort": 1 }, { "id": null, "effort": 2 }, { "id": 7, "effort": 3 }]);

    assert_eq!(
        projected(&body, "/effort", &[])?,
        (json!([{}, { "id": null }, { "id": 7 }]), vec![])
    );

    Ok(())
}

#[test]
fn a_hook_that_fails_is_the_unexpected_failure_even_as_a_denial() -> Result<(), BoxError> {
    for decision in [
        Decision::Internal("the rights are gone".into()),
        Decision::Deny(Failure::unexpected("the rights are gone")),
    ] {
        let mut body = RestrictedBody::new(SCHEMA, &json!({ "effort": 1 }))?;
        let holders = body.holders(SCHEMA, "/effort");
        let [holder] = holders.as_slice() else {
            return Err("not one holder".into());
        };

        assert!(body.settle(holder, decision).is_err());
    }

    Ok(())
}

#[test]
fn debug_shows_nothing_of_the_body() -> Result<(), BoxError> {
    let body = RestrictedBody::new(SCHEMA, &json!({ "secret key": { "effort": "secret" } }))?;
    let text = format!("{body:?} {:?}", body.holders(SCHEMA, "/*/effort"));

    assert!(!text.contains("secret"), "{text}");
    assert!(text.contains("effort"), "{text}");

    Ok(())
}
