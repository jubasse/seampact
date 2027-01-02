//! Compiled by `router_module.rs` beside the generated modules: apps behind the routers of paged lists, one with a
//! list of each position, one whose items keep a member behind a right.

use std::error::Error;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request};
use seampact_axum::Options;
use serde_json::{Value, json};
use tower::ServiceExt;

mod store;

use store::{MemoryStore, add, copy_of};

type TestResult = Result<(), Box<dyn Error>>;

const BEARER: &str = "Bearer 00000000-0000-4000-8000-000000000001";
/// A caller who may see the guarded member of no task.
const LIMITED_BEARER: &str = "Bearer 00000000-0000-4000-8000-000000000004";
const TASKS: &str = "/v1/channels/10000000-0000-4000-8000-000000000001/tasks";
const SHOWN_TASK: &str = "20000000-0000-4000-8000-000000000001";
/// Its `x/y` is denied to the caller.
const KEPT_TASK: &str = "20000000-0000-4000-8000-0000000000aa";

/// The token is the user's id.
fn token(request: &seampact_axum::HookRequest<'_>) -> Option<String> {
    let header = request.headers().get("authorization")?.to_str().ok()?;

    header.strip_prefix("Bearer ").map(str::to_owned)
}

mod positions {
    use seampact_runtime::Authentication;
    use served_api::paged::handlers::*;
    use served_api::paged::hooks::{AuthenticateUser, TasksPagingHooks, UserDenial};
    use served_api::paged::operations::*;
    use served_api::paged::rules::TasksPagingInputRules;
    use served_api::paged::schemas::{Note, UserPrincipal};

    pub struct App;

    fn notes() -> Vec<Note> {
        vec![Note {
            note_id: "n1".to_owned(),
            text: "one".to_owned(),
        }]
    }

    impl CappedEndpoints for App {
        async fn list_capped(
            &self,
            _: ListCappedContext,
            _: ListCappedInput,
        ) -> Result<ListCappedResult, ListCappedErrors> {
            Ok(ListCappedPage {
                items: notes(),
                total: 7,
                more: true,
            }
            .into())
        }
    }

    impl ChangesEndpoints for App {
        async fn list_changes(
            &self,
            _: ListChangesContext,
            _: ListChangesInput,
        ) -> Result<ListChangesResult, ListChangesErrors> {
            Ok(ListChangesPage {
                items: notes(),
                complete: false,
                next_since: "s 9".to_owned(),
            }
            .into())
        }
    }

    impl EventsEndpoints for App {
        async fn list_events(
            &self,
            _: ListEventsContext,
            _: ListEventsInput,
        ) -> Result<ListEventsResult, ListEventsErrors> {
            Ok(ListEventsPage {
                items: notes(),
                more: true,
            }
            .into())
        }
    }

    impl NotesEndpoints for App {
        async fn list_notes(
            &self,
            _: ListNotesContext,
            _: ListNotesInput,
        ) -> Result<ListNotesResult, ListNotesErrors> {
            Ok(ListNotesPage {
                items: notes(),
                next_cursor: Some("n1".to_owned()),
                previous_cursor: Some("n0".to_owned()),
                more: true,
            }
            .into())
        }
    }

    pub struct Hooks;

    impl TasksPagingHooks for Hooks {
        async fn authenticate_user(
            &self,
            request: AuthenticateUser<'_>,
        ) -> Authentication<UserPrincipal, UserDenial> {
            match super::token(request.request) {
                Some(user_id) => Authentication::Authenticated(UserPrincipal { user_id }),
                None => Authentication::Denied(UserDenial::ApiUnauthenticated),
            }
        }
    }

    pub struct Rules;

    impl TasksPagingInputRules for Rules {}
}

mod listed {
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use seampact_runtime::{Authentication, Decision, ScopeResolution};
    use served_api::listed::handlers::TasksEndpoints;
    use served_api::listed::hooks::*;
    use served_api::listed::operations::*;
    use served_api::listed::rules::TasksInputRules;
    use served_api::listed::schemas::{ApiForbiddenParams, Task, TaskState, UserPrincipal};

    use super::{KEPT_TASK, LIMITED_BEARER, SHOWN_TASK, add};

    pub struct App;

    fn task(task_id: &str) -> Task {
        Task {
            task_id: task_id.to_owned(),
            title: "Write".to_owned(),
            state: TaskState::Open,
            effort: None,
            version: 1,
            created_at: "2026-01-01T00:00:00Z".to_owned(),
            x_y: Some(5),
        }
    }

    fn tasks() -> Vec<Task> {
        vec![task(SHOWN_TASK), task(KEPT_TASK)]
    }

    impl TasksEndpoints for App {
        type ChannelScope = ();

        async fn list_tasks(
            &self,
            _: ListTasksContext<()>,
            _: ListTasksInput,
        ) -> Result<ListTasksResult, ListTasksErrors> {
            Ok(ListTasksPage {
                items: tasks(),
                next_cursor: Some("c2".to_owned()),
            }
            .into())
        }

        async fn find(&self, _: FindContext<()>, _: FindInput) -> Result<FindResult, FindErrors> {
            Ok(FindPage {
                items: tasks(),
                next_cursor: Some("c2".to_owned()),
            }
            .into())
        }

        async fn chart(
            &self,
            _: ChartContext<()>,
            _: ChartInput,
        ) -> Result<ChartResult, ChartErrors> {
            let tasks: BTreeMap<String, Task> = tasks()
                .into_iter()
                .map(|task| (task.task_id.clone(), task))
                .collect();

            Ok(tasks.into())
        }

        async fn browse(
            &self,
            _: BrowseContext,
            _: BrowseInput,
        ) -> Result<BrowseResult, BrowseErrors> {
            Ok(BrowsePage {
                items: tasks(),
                next_cursor: None,
            }
            .into())
        }

        async fn explore(
            &self,
            _: ExploreContext,
            _: ExploreInput,
        ) -> Result<ExploreResult, ExploreErrors> {
            Ok(ExplorePage {
                items: tasks(),
                next_cursor: None,
            }
            .into())
        }
    }

    /// Keeps the ids of the tasks a right was asked of.
    pub struct Hooks {
        pub asked: Arc<Mutex<Vec<String>>>,
    }

    /// Denies the member of one task, and that of every task to one caller.
    fn is_denied(task_id: &str, principal: Option<&UserPrincipal>) -> bool {
        let is_limited =
            principal.is_some_and(|principal| LIMITED_BEARER.ends_with(&principal.user_id));

        is_limited || task_id == KEPT_TASK
    }

    impl TasksHooks for Hooks {
        type ChannelScope = ();

        async fn authenticate_user(
            &self,
            request: AuthenticateUser<'_>,
        ) -> Authentication<UserPrincipal, UserDenial> {
            match super::token(request.request) {
                Some(user_id) => Authentication::Authenticated(UserPrincipal { user_id }),
                None => Authentication::Denied(UserDenial::ApiUnauthenticated),
            }
        }

        async fn resolve_channel(
            &self,
            _: ResolveChannel<'_>,
        ) -> ScopeResolution<(), ScopeChannelDenial> {
            ScopeResolution::Resolved(())
        }

        async fn decide_right_tasks_see_effort(
            &self,
            request: DecideRightTasksSeeEffort<'_, ()>,
        ) -> Decision<RightTasksSeeEffortDenial> {
            add(&self.asked, request.subject_id.to_owned());

            if is_denied(request.subject_id, Some(request.principal)) {
                Decision::Deny(RightTasksSeeEffortDenial::ApiForbidden(
                    ApiForbiddenParams { pointer: None },
                ))
            } else {
                Decision::Allow
            }
        }

        async fn decide_right_tasks_see_open(
            &self,
            request: DecideRightTasksSeeOpen<'_>,
        ) -> Decision<RightTasksSeeOpenDenial> {
            add(&self.asked, request.subject_id.to_owned());

            if is_denied(request.subject_id, request.principal) {
                Decision::Deny(RightTasksSeeOpenDenial::ApiForbidden(ApiForbiddenParams {
                    pointer: None,
                }))
            } else {
                Decision::Allow
            }
        }
    }

    pub struct Rules;

    impl TasksInputRules for Rules {}
}

struct Answer {
    status: u16,
    headers: HeaderMap,
    /// Null when it is empty.
    body: Value,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

async fn send(
    app: Router,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
) -> Result<Answer, Box<dyn Error>> {
    let mut request = Request::builder().method(method).uri(path);

    for (name, value) in headers {
        request = request.header(*name, *value);
    }

    let response = app.oneshot(request.body(Body::empty())?).await?;
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let bytes = to_bytes(response.into_body(), usize::MAX).await?;
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)?
    };

    Ok(Answer {
        status,
        headers,
        body,
    })
}

async fn positions(path: &str) -> Result<Answer, Box<dyn Error>> {
    let app = served_api::paged::router::router(
        positions::App,
        positions::Hooks,
        positions::Rules,
        Options::new(),
    )?;

    send(app, "GET", path, &[("authorization", BEARER)]).await
}

/// The app of the listed tasks, its store and what its right was asked of.
struct Listed {
    app: Router,
    store: Arc<MemoryStore>,
    asked: Arc<Mutex<Vec<String>>>,
}

fn listed() -> Result<Listed, Box<dyn Error>> {
    let store = Arc::new(MemoryStore::default());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let hooks = listed::Hooks {
        asked: Arc::clone(&asked),
    };
    let app = served_api::listed::router::router(
        listed::App,
        hooks,
        listed::Rules,
        Arc::clone(&store),
        Options::new(),
    )?;

    Ok(Listed { app, store, asked })
}

/// The tasks of `listed`, the denied member gone from the second.
fn restricted_tasks() -> Value {
    let task = |task_id: &str| {
        json!({
            "taskId": task_id, "title": "Write", "state": "open", "version": 1,
            "createdAt": "2026-01-01T00:00:00Z",
        })
    };
    let mut shown = task(SHOWN_TASK);

    shown["x/y"] = json!(5);

    json!([shown, task(KEPT_TASK)])
}

/// The tasks of `listed`, the guarded member gone from each.
fn hidden_tasks() -> Value {
    let mut tasks = restricted_tasks();

    for task in tasks.as_array_mut().into_iter().flatten() {
        if let Some(members) = task.as_object_mut() {
            members.remove("x/y");
        }
    }

    tasks
}

fn notes() -> Value {
    json!([{ "noteId": "n1", "text": "one" }])
}

#[tokio::test]
async fn a_numbered_page_has_its_headers_links_and_clamped_limit() -> TestResult {
    let answer = positions("/paging/v1/capped?page=2&limit=500").await?;

    assert_eq!(
        (answer.status, &answer.body),
        (
            200,
            &json!({ "data": notes(), "has_more": true, "limit": 3 })
        )
    );
    assert_eq!(answer.header("x-total"), Some("7"));
    assert_eq!(
        answer.header("link"),
        Some(
            "<?page=2&limit=500>; rel=\"self\", <?limit=500&page=1>; rel=\"first\", \
             <?limit=500&page=1>; rel=\"previous\", <?limit=500&page=3>; rel=\"next\", \
             <?limit=500&page=3>; rel=\"last\""
        )
    );

    let first = positions("/paging/v1/capped").await?;

    assert_eq!(first.body["limit"], 2, "{}", first.body);

    Ok(())
}

#[tokio::test]
async fn an_offset_page_is_served_with_the_limit_the_handler_is_handed() -> TestResult {
    let answer = positions("/paging/v1/events?since=20").await?;

    assert_eq!(
        (answer.status, answer.body),
        (
            200,
            json!({ "data": notes(), "has_more": true, "limit": 10 })
        )
    );

    Ok(())
}

#[tokio::test]
async fn a_cursor_page_goes_both_ways_and_refuses_both_cursors_at_once() -> TestResult {
    let answer = positions("/paging/v1/notes?ending_before=n2").await?;

    assert_eq!(
        (answer.status, answer.body),
        (
            200,
            json!({
                "object": "list", "data": notes(), "has_more": true, "url": "/paging/v1/notes",
            })
        )
    );

    let refused = positions("/paging/v1/notes?ending_before=n2&starting_after=n0").await?;

    assert_eq!(refused.status, 400, "{}", refused.body);
    assert_eq!(refused.body["code"], "api.schema_invalid");

    Ok(())
}

#[tokio::test]
async fn a_feed_is_served_with_its_meta_and_the_next_position() -> TestResult {
    let answer = positions("/paging/v1/changes?since=s1").await?;

    assert_eq!(
        (answer.status, answer.body),
        (
            200,
            json!({
                "items": notes(), "next": "s 9", "complete": false, "limit": 10,
                "meta": { "shown": 10 },
            })
        )
    );

    Ok(())
}

#[tokio::test]
async fn an_item_of_a_page_keeps_from_a_caller_the_member_their_right_denies() -> TestResult {
    let listed = listed()?;
    let answer = send(listed.app, "GET", TASKS, &[("authorization", BEARER)]).await?;

    assert_eq!((answer.status, &answer.body), (200, &restricted_tasks()));
    assert_eq!(answer.header("link"), Some("<?cursor=c2>; rel=\"next\""));
    assert_eq!(copy_of(&listed.asked), [SHOWN_TASK, KEPT_TASK]);

    Ok(())
}

#[tokio::test]
async fn a_repeated_request_replays_its_page() -> TestResult {
    let listed = listed()?;
    let path = format!("{TASKS}/find?limit=2");
    let headers = [("authorization", BEARER), ("idempotency-key", "k-1")];
    let first = send(listed.app.clone(), "POST", &path, &headers).await?;
    let again = send(listed.app, "POST", &path, &headers).await?;

    for answer in [&first, &again] {
        assert_eq!((answer.status, &answer.body), (200, &restricted_tasks()));
        assert_eq!(
            answer.header("link"),
            Some("<?limit=2&cursor=c2>; rel=\"next\"")
        );
    }

    assert_eq!(first.header("idempotency-replayed"), None);
    assert_eq!(again.header("idempotency-replayed"), Some("true"));
    assert_eq!(copy_of(&listed.store.calls), ["begin", "complete", "begin"]);
    assert_eq!(copy_of(&listed.store.claims).len(), 2);

    Ok(())
}

#[tokio::test]
async fn a_guest_loses_the_guarded_member_of_each_item_of_a_page_without_a_question() -> TestResult {
    let listed = listed()?;
    let answer = send(listed.app, "GET", &format!("{TASKS}/browse"), &[]).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body, hidden_tasks());
    assert!(copy_of(&listed.asked).is_empty());

    Ok(())
}

#[tokio::test]
async fn a_guest_is_asked_a_right_open_to_guests_for_each_item_of_a_page() -> TestResult {
    let listed = listed()?;
    let answer = send(listed.app, "GET", &format!("{TASKS}/explore"), &[]).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body, restricted_tasks());
    assert_eq!(copy_of(&listed.asked), [SHOWN_TASK, KEPT_TASK]);

    Ok(())
}

/// The answer to a read of `path` by a caller, none for a guest, who holds the reply of the tag `known`.
async fn read(
    path: &str,
    bearer: Option<&str>,
    known: Option<&str>,
) -> Result<Answer, Box<dyn Error>> {
    let headers: Vec<(&str, &str)> = [("authorization", bearer), ("if-none-match", known)]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();

    send(listed()?.app, "GET", path, &headers).await
}

/// Asserts that two callers of `path` get the bodies given, each under a tag which is a 304 for that caller only.
async fn assert_read_apart(path: &str, callers: [(Option<&str>, Value); 2]) -> TestResult {
    let mut tags = Vec::new();

    for (bearer, body) in &callers {
        let answer = read(path, *bearer, None).await?;

        assert_eq!((answer.status, &answer.body), (200, body), "{path} {bearer:?}");
        tags.push(answer.header("etag").ok_or("no etag")?.to_owned());
    }

    assert_ne!(tags[0], tags[1], "{path}");

    for (index, (bearer, body)) in callers.iter().enumerate() {
        let full = read(path, *bearer, None).await?;
        let own = read(path, *bearer, Some(&tags[index])).await?;
        let other = read(path, *bearer, Some(&tags[1 - index])).await?;

        assert_eq!((own.status, &own.body), (304, &Value::Null), "{path} {bearer:?}");
        assert_eq!((other.status, &other.body), (200, body), "{path} {bearer:?}");

        for name in ["etag", "cache-control", "vary", "link"] {
            assert_eq!(own.header(name), full.header(name), "{path} {bearer:?} {name}");
        }
    }

    Ok(())
}

#[tokio::test]
async fn a_cached_page_has_a_tag_for_what_each_caller_may_see() -> TestResult {
    let callers = [
        (Some(BEARER), restricted_tasks()),
        (Some(LIMITED_BEARER), hidden_tasks()),
    ];
    let page = read(TASKS, Some(BEARER), None).await?;

    assert_eq!(page.header("cache-control"), Some("private, max-age=60"));
    assert_eq!(page.header("link"), Some("<?cursor=c2>; rel=\"next\""));

    assert_read_apart(TASKS, callers).await
}

#[tokio::test]
async fn a_304_is_answered_after_the_rights_of_the_page_are_asked_again() -> TestResult {
    let page = read(TASKS, Some(BEARER), None).await?;
    let tag = page.header("etag").ok_or("no etag")?;
    let listed = listed()?;
    let headers = [("authorization", BEARER), ("if-none-match", tag)];
    let answer = send(listed.app, "GET", TASKS, &headers).await?;

    assert_eq!(answer.status, 304);
    assert_eq!(copy_of(&listed.asked), [SHOWN_TASK, KEPT_TASK]);

    Ok(())
}

#[tokio::test]
async fn a_guest_and_a_caller_read_a_cached_page_under_directives_of_their_own() -> TestResult {
    let browse = format!("{TASKS}/browse");
    let explore = format!("{TASKS}/explore");

    for path in [&browse, &explore] {
        for (bearer, expected) in [
            (None, "public, max-age=60"),
            (Some(BEARER), "private, max-age=60"),
        ] {
            let answer = read(path, bearer, None).await?;

            assert_eq!(answer.header("cache-control"), Some(expected), "{path} {bearer:?}");
            assert_eq!(answer.header("vary"), Some("Authorization, Cookie"), "{path}");
        }
    }

    // The right of `browse` is no guest's, that of `explore` is open to them.
    assert_read_apart(
        &browse,
        [(None, hidden_tasks()), (Some(BEARER), restricted_tasks())],
    )
    .await?;
    assert_read_apart(
        &explore,
        [
            (None, restricted_tasks()),
            (Some(LIMITED_BEARER), hidden_tasks()),
        ],
    )
    .await
}

#[tokio::test]
async fn a_member_of_each_value_of_a_cached_table_is_kept_from_who_may_not_see_it() -> TestResult {
    let chart = |tasks: &Value| json!({ SHOWN_TASK: tasks[0], KEPT_TASK: tasks[1] });
    let callers = [
        (Some(BEARER), chart(&restricted_tasks())),
        (Some(LIMITED_BEARER), chart(&hidden_tasks())),
    ];

    assert_read_apart(&format!("{TASKS}/{SHOWN_TASK}/chart"), callers).await
}
