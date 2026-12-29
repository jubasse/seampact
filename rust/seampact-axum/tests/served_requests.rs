//! The steps of the crate around a handler, called over a real socket by a client that writes its own bytes.

use std::convert;
use std::error::Error;
use std::future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::response::Response;
use http_body_util::Limited;
use seampact_axum::{
    HookRequest, Options, catch_panic, open_request, read_body, request_headers, respond,
    store_spawner,
};
use seampact_runtime::{
    AbsentMember, ApiContract, BodyContract, BoxError, ClaimId, Claimed, ErrorContract,
    ErrorFormat, Failure, Headers, IdempotencyBegin, IdempotencyClaim, IdempotencyContract,
    IdempotencyStore, JsonResponse, MemberName, Method, ObjectTemplate, OperationContract,
    ParameterRule, PathSegment, PathTemplate, RawBody, RefusalContract, RefusalRole, Reply,
    RequestContract, ScalarDecoding, SlotPath, StoredReply, Template, TemplateMember, WireDecoding,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time;

const TEXT: WireDecoding = WireDecoding::One(ScalarDecoding::Text);
const BODY_LIMIT_BYTES: usize = 16;
/// Far longer than any step takes: reaching it is a failure.
const PATIENCE: Duration = Duration::from_secs(10);
/// Long enough for the client to leave while the store still works.
const STORE_DELAY: Duration = Duration::from_millis(100);

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[TemplateMember::new(
        MemberName::Fixed("code"),
        Template::Slot(SlotPath::new("code", &[])),
    )])),
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static INVALID: ErrorContract = ErrorContract::new("api.invalid", 400, "invalid");
static TOO_LARGE: ErrorContract = ErrorContract::new("api.tooLarge", 413, "too large");
static API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &INTERNAL);
static LABEL_TASK: OperationContract = OperationContract::new(
    &API,
    "labelTask",
    &FORMAT,
    &[
        RefusalContract::new(RefusalRole::PayloadTooLarge, &TOO_LARGE),
        RefusalContract::new(RefusalRole::SchemaInvalid, &INVALID),
    ],
);
static REQUEST: RequestContract = RequestContract::new(PathTemplate::new(&[
    PathSegment::Literal("v1"),
    PathSegment::Literal("tasks"),
    PathSegment::Parameter(ParameterRule::new("taskId", TEXT)),
    PathSegment::Parameter(ParameterRule::new("label", TEXT)),
]))
.with_headers(&[ParameterRule::new("idempotency-key", TEXT)])
.with_body(BodyContract::new(
    "application/json",
    BODY_LIMIT_BYTES,
    RawBody::Dropped,
));
static IDEMPOTENCY: IdempotencyContract = IdempotencyContract::new(
    &LABEL_TASK,
    Method::Post,
    "/v1/tasks/{taskId}/{label}",
    "Idempotency-Key",
    "Idempotency-Replayed",
    Duration::from_secs(60),
);
static LABELLED: JsonResponse = JsonResponse::new(200, "application/json");

type TestResult = Result<(), Box<dyn Error>>;

/// Tells its calls to the test.
struct EventStore {
    events: UnboundedSender<String>,
    /// What it answers to every claim.
    stored_reply: Option<StoredReply>,
}

impl EventStore {
    fn tell(&self, event: &str) {
        self.events.send(event.to_owned()).ok();
    }
}

impl IdempotencyStore for EventStore {
    async fn begin(&self, _: &IdempotencyClaim) -> Result<IdempotencyBegin, BoxError> {
        if let Some(reply) = &self.stored_reply {
            return Ok(IdempotencyBegin::Replay(reply.clone()));
        }

        self.tell("begin");
        time::sleep(STORE_DELAY).await;
        self.tell("begun");

        Ok(IdempotencyBegin::Started)
    }

    fn complete(
        &self,
        _: &ClaimId,
        _: StoredReply,
    ) -> impl Future<Output = Result<(), BoxError>> + Send {
        self.tell("complete");

        future::ready(Ok(()))
    }

    fn abandon(&self, _: &ClaimId) -> impl Future<Output = Result<(), BoxError>> + Send {
        self.tell("abandon");

        future::ready(Ok(()))
    }
}

#[derive(Clone)]
struct App {
    store: Arc<EventStore>,
    options: Options,
}

/// What a generated route does, by hand.
async fn serve(State(app): State<App>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let outcome = catch_panic(async {
        let headers = request_headers(&parts.headers);
        let head = open_request(&REQUEST, &parts, &headers)?;
        let request = read_body(head, body).await?;
        let claimed = IDEMPOTENCY
            .claim(&request, None, Arc::clone(&app.store), store_spawner()?)
            .await?;

        let guard = match claimed {
            Claimed::Started(guard) => guard,
            Claimed::Replay(reply) => return Ok(reply),
        };

        let answer = json!({
            "path": request.path(),
            "body": request.body(),
            "client": app.options.client_address(&parts),
        });
        let reply = label_task(&app, &request.path()["label"], &answer).await?;
        guard.settle(&reply).await;

        Ok(reply)
    })
    .await
    .and_then(convert::identity);

    if let Err(failure) = &outcome {
        app.store.tell(&failure.to_string());
    }

    respond(&LABEL_TASK, &parts, outcome, |error| {
        app.store.tell(&format!("hook: {}", error.cause));
        assert_ne!(parts.uri.query(), Some("hook=panics"), "the hook panics");
    })
}

async fn label_task(app: &App, label: &Value, answer: &Value) -> Result<Reply, Failure> {
    app.store.tell("handler");

    assert!(label != "panic", "no label {label}");

    if label == "wait" {
        time::sleep(PATIENCE).await;
    }

    LABELLED.reply(Headers::new(), "/", answer)
}

struct Served {
    address: SocketAddr,
    events: UnboundedReceiver<String>,
}

impl Served {
    async fn start() -> Result<Self, Box<dyn Error>> {
        Self::start_with(None, convert::identity).await
    }

    async fn start_with(
        stored_reply: Option<StoredReply>,
        place: impl FnOnce(Router) -> Router,
    ) -> Result<Self, Box<dyn Error>> {
        let (sender, events) = mpsc::unbounded_channel();
        let app = App {
            store: Arc::new(EventStore {
                events: sender,
                stored_reply,
            }),
            options: Options::new(),
        };
        let router = place(Router::new().fallback(serve).with_state(app));
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;

        tokio::spawn(async move {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
        });

        Ok(Self { address, events })
    }

    async fn send(&self, request: &str) -> Result<TcpStream, Box<dyn Error>> {
        let mut client = TcpStream::connect(self.address).await?;
        client.write_all(request.as_bytes()).await?;

        Ok(client)
    }

    /// The whole reply to a request that asks to close the connection.
    async fn reply_to(&self, request: &str) -> Result<String, Box<dyn Error>> {
        let mut client = self.send(request).await?;
        let mut reply = Vec::new();
        time::timeout(PATIENCE, client.read_to_end(&mut reply)).await??;

        Ok(String::from_utf8(reply)?)
    }

    async fn next_event(&mut self) -> Result<String, Box<dyn Error>> {
        time::timeout(PATIENCE, self.events.recv())
            .await?
            .ok_or_else(|| "the server is gone".into())
    }

    async fn expect_events(&mut self, expected: &[&str]) -> TestResult {
        for event in expected {
            assert_eq!(self.next_event().await?, *event, "among {expected:?}");
        }

        Ok(())
    }
}

/// A request up to the end of its headers.
fn head(target: &str, headers: &[&str]) -> String {
    let mut lines = vec![
        format!("POST {target} HTTP/1.1"),
        "host: localhost".to_owned(),
        "connection: close".to_owned(),
    ];
    lines.extend(headers.iter().map(|&header| header.to_owned()));

    format!("{}\r\n\r\n", lines.join("\r\n"))
}

fn chunked(body: &str) -> String {
    let head = head(
        "/v1/tasks/1/a",
        &[
            "content-type: application/json",
            "transfer-encoding: chunked",
        ],
    );

    format!("{head}{:x}\r\n{body}\r\n0\r\n\r\n", body.len())
}

fn assert_reply(reply: &str, status: &str, body: &str) {
    assert!(
        reply.starts_with(&format!("HTTP/1.1 {status} ")),
        "{status} expected: {reply}"
    );
    assert!(reply.ends_with(body), "{body} expected: {reply}");
}

#[tokio::test]
async fn a_declared_length_over_the_limit_is_refused_before_any_byte_comes() -> TestResult {
    let served = Served::start().await?;
    let request = head(
        "/v1/tasks/1/a",
        &["content-type: application/json", "content-length: 17"],
    );

    assert_reply(
        &served.reply_to(&request).await?,
        "413",
        r#"{"code":"api.tooLarge"}"#,
    );

    Ok(())
}

#[tokio::test]
async fn a_body_without_a_length_is_read_up_to_the_limit() -> TestResult {
    let served = Served::start().await?;
    let at_the_limit = r#""fourteen chars""#;
    assert_eq!(at_the_limit.len(), BODY_LIMIT_BYTES);

    let reply = served.reply_to(&chunked(at_the_limit)).await?;
    assert_reply(&reply, "200", "}");
    assert!(reply.contains(at_the_limit), "{reply}");

    let past_the_limit = r#""fifteen chars!!""#;
    assert_reply(
        &served.reply_to(&chunked(past_the_limit)).await?,
        "413",
        r#"{"code":"api.tooLarge"}"#,
    );

    Ok(())
}

#[tokio::test]
async fn the_limit_of_a_layer_of_the_app_is_a_limit_too() -> TestResult {
    let (parts, ()) = Request::builder()
        .uri("/v1/tasks/1/a")
        .header("content-type", "application/json")
        .header("transfer-encoding", "chunked")
        .body(())?
        .into_parts();
    let head = open_request(&REQUEST, &parts, &request_headers(&parts.headers))?;
    let body = Body::new(Limited::new(Body::from("[1,2,3]"), 4));

    let refusal = read_body(head, body)
        .await
        .expect_err("a body cut at 4 bytes");
    assert_eq!(LABEL_TASK.failure_reply(refusal).reply.status(), 413);

    Ok(())
}

#[tokio::test]
async fn a_client_that_leaves_inside_its_body_is_not_over_the_limit() -> TestResult {
    let mut served = Served::start().await?;
    let request = head(
        "/v1/tasks/1/a",
        &["content-type: application/json", "content-length: 10"],
    );
    let mut client = served.send(&format!("{request}[1,")).await?;
    client.shutdown().await?;

    served
        .expect_events(&["the request is refused as schemaInvalid"])
        .await
}

#[tokio::test]
async fn the_path_is_read_as_the_client_wrote_it() -> TestResult {
    let served = Served::start().await?;

    let reply = served
        .reply_to(&head("/v1/tasks/1%2Fcomments/a|b?label=c", &[]))
        .await?;
    assert_reply(&reply, "200", "}");

    let (_, body) = reply.split_once("\r\n\r\n").ok_or("a reply with a body")?;
    let answer: Value = serde_json::from_str(body)?;
    assert_eq!(
        answer,
        json!({
            "path": { "taskId": "1/comments", "label": "a|b" },
            "body": null,
            "client": "127.0.0.1",
        })
    );

    assert_reply(
        &served.reply_to(&head("/v1/tasks/%FF/a", &[])).await?,
        "400",
        r#"{"code":"api.invalid"}"#,
    );

    Ok(())
}

#[tokio::test]
async fn a_nested_router_answers_the_500_and_names_the_fix() -> TestResult {
    let mut served = Served::start_with(None, |router| Router::new().nest("/api", router)).await?;
    let reply = served.reply_to(&head("/api/v1/tasks/1/a", &[])).await?;

    assert_reply(&reply, "500", r#"{"code":"api.internal"}"#);
    served.next_event().await?;
    let cause = served.next_event().await?;
    assert!(
        cause.contains("nested under '/api'") && cause.contains("`Router::merge`"),
        "{cause}"
    );

    Ok(())
}

#[tokio::test]
async fn a_panic_of_the_handler_answers_the_500_and_releases_the_claim() -> TestResult {
    let mut served = Served::start().await?;
    let request = head("/v1/tasks/1/panic", &["idempotency-key: k"]);

    assert_reply(
        &served.reply_to(&request).await?,
        "500",
        r#"{"code":"api.internal"}"#,
    );
    served.expect_events(&["begin", "begun", "handler"]).await?;

    let mut last_events = Vec::new();
    for _ in 0..3 {
        last_events.push(served.next_event().await?);
    }

    let hook_event = r#"hook: the app's code panicked: no label "panic""#;
    for expected in ["abandon", hook_event] {
        assert!(
            last_events.iter().any(|event| event == expected),
            "{expected} among {last_events:?}"
        );
    }

    Ok(())
}

#[tokio::test]
async fn a_panic_of_the_error_hook_changes_no_reply() -> TestResult {
    let served = Served::start().await?;
    let request = head("/v1/tasks/1/panic?hook=panics", &[]);

    assert_reply(
        &served.reply_to(&request).await?,
        "500",
        r#"{"code":"api.internal"}"#,
    );

    Ok(())
}

#[tokio::test]
async fn a_stored_reply_http_cannot_carry_is_the_500() -> TestResult {
    let headers = Headers::from_iter([("x-note", "two\r\nlines")]);
    let stored_reply = StoredReply::new(200, headers, Vec::new());
    let mut served = Served::start_with(Some(stored_reply), convert::identity).await?;
    let request = head("/v1/tasks/1/a", &["idempotency-key: k"]);

    assert_reply(
        &served.reply_to(&request).await?,
        "500",
        r#"{"code":"api.internal"}"#,
    );
    let cause = served.next_event().await?;
    assert!(
        cause.starts_with("hook: the reply has a 'x-note' header"),
        "{cause}"
    );

    Ok(())
}

#[tokio::test]
async fn a_client_that_leaves_during_the_handler_frees_its_key() -> TestResult {
    let mut served = Served::start().await?;
    let client = served
        .send(&head("/v1/tasks/1/wait", &["idempotency-key: k"]))
        .await?;

    served.expect_events(&["begin", "begun", "handler"]).await?;
    drop(client);

    served.expect_events(&["abandon"]).await
}

#[tokio::test]
async fn a_claim_the_store_records_after_the_client_left_is_freed() -> TestResult {
    let mut served = Served::start().await?;
    let client = served
        .send(&head("/v1/tasks/1/a", &["idempotency-key: k"]))
        .await?;

    served.expect_events(&["begin"]).await?;
    drop(client);

    served.expect_events(&["begun", "abandon"]).await
}

#[tokio::test]
async fn the_view_of_a_hook_shows_no_header_and_no_path_in_a_log() -> TestResult {
    let (parts, ()) = Request::builder()
        .uri("/v1/tasks?signature=secret")
        .header("authorization", "Bearer secret")
        .body(())?
        .into_parts();
    let view = HookRequest::new(&parts);

    assert_eq!(view.uri().query(), Some("signature=secret"));
    assert_eq!(view.headers().len(), 1);
    assert_eq!(format!("{view:?}"), "HookRequest { method: GET, .. }");

    Ok(())
}

#[test]
fn a_store_task_needs_a_tokio_runtime() {
    assert!(store_spawner().is_err());
}
