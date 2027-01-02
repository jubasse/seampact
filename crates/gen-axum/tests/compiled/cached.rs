//! Compiled by `router_module.rs` beside the generated modules: apps behind the routers of cached reads, and of a
//! posted reply that is never stored.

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
/// Has no preferences.
const NOBODY: &str = "Bearer 00000000-0000-4000-8000-000000000002";
const NOTE_ID: &str = "30000000-0000-4000-8000-000000000001";
const PREFERENCES: &str = "/v1/me/preferences";
const DIGEST: &str = "/responses/v1/digest";
const NOTE: &str = "/responses/v1/notes/30000000-0000-4000-8000-000000000001";
const NOTE_KEY: &str = "/responses/v1/notes/30000000-0000-4000-8000-000000000001/key";

/// The token is the user's id.
fn token(request: &seampact_axum::HookRequest<'_>) -> Option<String> {
    let header = request.headers().get("authorization")?.to_str().ok()?;

    header.strip_prefix("Bearer ").map(str::to_owned)
}

mod preferences {
    use seampact_runtime::Authentication;
    use served_api::preferences::handlers::PreferencesEndpoints;
    use served_api::preferences::hooks::{AuthenticateUser, TasksHooks, UserDenial};
    use served_api::preferences::operations::*;
    use served_api::preferences::schemas::{Preferences, UserPrincipal};

    use super::NOBODY;

    pub struct App;

    impl PreferencesEndpoints for App {
        async fn get_preferences(
            &self,
            context: GetPreferencesContext,
            _: GetPreferencesInput,
        ) -> Result<GetPreferencesResult, GetPreferencesErrors> {
            if NOBODY.ends_with(&context.principal.user_id) {
                return Err(GetPreferencesErrors::ApiNotFound);
            }

            Ok(Preferences {
                locale: "fr".to_owned(),
                digest: None,
            }
            .into())
        }
    }

    pub struct Hooks;

    impl TasksHooks for Hooks {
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
}

mod responses {
    use std::sync::{Arc, Mutex};

    use seampact_runtime::Authentication;
    use served_api::responses::handlers::{NotesEndpoints, ResponsesEndpoints};
    use served_api::responses::hooks::{AuthenticateUser, TasksResponsesHooks, UserDenial};
    use served_api::responses::operations::*;
    use served_api::responses::schemas::{Note, NoteKey, UserPrincipal};

    use super::{NOTE_ID, add};

    pub struct App {
        /// The notes whose key `rotate` was asked for.
        pub rotated: Arc<Mutex<Vec<String>>>,
    }

    fn note(note_id: String) -> Note {
        Note {
            note_id,
            text: "one".to_owned(),
            revision: 1,
        }
    }

    fn key_of(note_id: String) -> NoteKey {
        NoteKey {
            note_id,
            secret: "s".to_owned(),
        }
    }

    impl ResponsesEndpoints for App {
        async fn digest(
            &self,
            _: DigestContext,
            _: DigestInput,
        ) -> Result<DigestResult, DigestErrors> {
            Ok(note(NOTE_ID.to_owned()).into())
        }
    }

    impl NotesEndpoints for App {
        async fn get_note(
            &self,
            _: GetNoteContext,
            input: GetNoteInput,
        ) -> Result<GetNoteResult, GetNoteErrors> {
            Ok(note(input.path.note_id).into())
        }

        async fn key_note(
            &self,
            _: KeyNoteContext,
            input: KeyNoteInput,
        ) -> Result<KeyNoteResult, KeyNoteErrors> {
            Ok(key_of(input.path.note_id).into())
        }

        async fn update_note(
            &self,
            _: UpdateNoteContext,
            _: UpdateNoteInput,
        ) -> Result<UpdateNoteResult, UpdateNoteErrors> {
            Err(UpdateNoteErrors::ApiNotFound)
        }

        async fn rotate(
            &self,
            _: RotateContext,
            input: RotateInput,
        ) -> Result<RotateResult, RotateErrors> {
            add(&self.rotated, input.path.note_id.clone());

            Ok(key_of(input.path.note_id).into())
        }
    }

    pub struct Hooks;

    impl TasksResponsesHooks for Hooks {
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
}

struct Answer {
    status: u16,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    /// The lines of the header `name`, joined as HTTP joins them; none when the reply has no such header.
    fn header(&self, name: &str) -> Option<String> {
        let lines: Vec<&str> = self
            .headers
            .get_all(name)
            .iter()
            .filter_map(|line| line.to_str().ok())
            .collect();

        (!lines.is_empty()).then(|| lines.join(", "))
    }

    fn assert_header_contains(&self, name: &str, parts: &[&str]) {
        let value = self.header(name).unwrap_or_default();

        for part in parts {
            assert!(value.contains(part), "{name}: '{value}' without {part}");
        }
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

    Ok(Answer {
        status,
        headers,
        body: String::from_utf8(bytes.to_vec())?,
    })
}

async fn read_preferences(headers: &[(&str, &str)]) -> Result<Answer, Box<dyn Error>> {
    let app = served_api::preferences::router::router(
        preferences::App,
        preferences::Hooks,
        served_api::preferences::rules::NoRules,
        Options::new(),
    )?;

    send(app, "GET", PREFERENCES, headers).await
}

/// The notes whose key a `rotate` handler was asked for.
type Rotated = Arc<Mutex<Vec<String>>>;

/// The router of the responses and what its `rotate` handler was asked.
fn responses_app() -> Result<(Router, Rotated), Box<dyn Error>> {
    let rotated = Arc::new(Mutex::new(Vec::new()));
    let app = served_api::responses::router::router(
        responses::App {
            rotated: Arc::clone(&rotated),
        },
        responses::Hooks,
        served_api::responses::rules::NoRules,
        Arc::new(MemoryStore::default()),
        Options::new(),
    )?;

    Ok((app, rotated))
}

#[tokio::test]
async fn a_cache_family_gives_the_cache_control_of_the_caller_with_vary() -> TestResult {
    let answer = read_preferences(&[("authorization", BEARER)]).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    answer.assert_header_contains("cache-control", &["max-age=60"]);
    answer.assert_header_contains("vary", &["Authorization"]);

    Ok(())
}

#[tokio::test]
async fn a_matching_if_none_match_is_the_304_without_a_body() -> TestResult {
    let first = read_preferences(&[("authorization", BEARER)]).await?;
    let etag = first.header("etag").ok_or("no etag")?;

    assert!(etag.contains('"'), "{etag}");

    let conditional = [("authorization", BEARER), ("if-none-match", etag.as_str())];
    let second = read_preferences(&conditional).await?;

    assert_eq!(second.status, 304, "{}", second.body);
    assert_eq!(second.body, "");

    Ok(())
}

#[tokio::test]
async fn an_if_none_match_on_an_error_gets_the_error_and_no_cache_header() -> TestResult {
    let answer = read_preferences(&[("authorization", NOBODY), ("if-none-match", "*")]).await?;

    assert_eq!(answer.status, 404, "{}", answer.body);

    for name in ["cache-control", "etag", "vary"] {
        assert_eq!(answer.header(name), None, "{name}");
    }

    Ok(())
}

#[tokio::test]
async fn every_directive_is_written_and_s_maxage_on_public_replies_only() -> TestResult {
    let directives = [
        "max-age=60",
        "stale-while-revalidate=30",
        "stale-if-error=3600",
        "immutable",
        "no-cache",
        "must-revalidate",
    ];
    let digest = send(responses_app()?.0, "GET", DIGEST, &[]).await?;

    assert_eq!(digest.status, 200, "{}", digest.body);
    digest.assert_header_contains("cache-control", &directives);
    digest.assert_header_contains("cache-control", &["public", "s-maxage=120"]);

    let bearer = [("authorization", BEARER)];
    let note = send(responses_app()?.0, "GET", NOTE, &bearer).await?;
    let cache_control = note.header("cache-control").unwrap_or_default();

    assert_eq!(note.status, 200, "{}", note.body);
    note.assert_header_contains("cache-control", &directives);
    note.assert_header_contains("cache-control", &["private"]);
    note.assert_header_contains("vary", &["Authorization"]);
    assert!(!cache_control.contains("s-maxage"), "{cache_control}");

    Ok(())
}

#[tokio::test]
async fn a_reply_with_a_sensitive_member_is_never_stored() -> TestResult {
    let bearer = [("authorization", BEARER)];
    let answer = send(responses_app()?.0, "GET", NOTE_KEY, &bearer).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    answer.assert_header_contains("cache-control", &["no-store"]);

    let body: Value = serde_json::from_str(&answer.body)?;

    assert_eq!(body["noteId"], json!(NOTE_ID));

    Ok(())
}

#[tokio::test]
async fn a_replayed_reply_keeps_its_no_store_and_is_never_a_304() -> TestResult {
    let (app, rotated) = responses_app()?;
    let headers = [
        ("authorization", BEARER),
        ("idempotency-key", "40000000-0000-4000-8000-000000000001"),
        ("if-none-match", "*"),
    ];

    let first = send(app.clone(), "POST", NOTE_KEY, &headers).await?;
    let replayed = send(app, "POST", NOTE_KEY, &headers).await?;

    assert_eq!(first.status, 200, "{}", first.body);
    assert_eq!(replayed.status, 200, "{}", replayed.body);
    assert_eq!(replayed.body, first.body);
    assert_eq!(first.header("idempotency-replayed"), None);
    assert!(replayed.header("idempotency-replayed").is_some());

    first.assert_header_contains("cache-control", &["no-store"]);

    for name in ["cache-control", "vary", "etag"] {
        assert_eq!(replayed.header(name), first.header(name), "{name}");
    }

    assert_eq!(copy_of(&rotated), [NOTE_ID]);

    Ok(())
}
