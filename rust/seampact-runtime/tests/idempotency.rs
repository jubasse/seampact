//! The claim of a request on its idempotency key, however the request ends.

use std::collections::HashMap;
use std::fmt::{self, Write};
use std::future;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use seampact_runtime::{
    AbsentMember, ApiContract, BoxError, Caller, ClaimId, Claimed, DecodedRequest, EmptyResponse,
    ErrorContract, ErrorFormat, Failure, Headers, IdempotencyBegin, IdempotencyClaim,
    IdempotencyContract, IdempotencyGuard, IdempotencyKeyParts, IdempotencyStore, Method,
    OperationContract, ParameterRule, PathSegment, PathTemplate, RefusalContract, RefusalRole,
    Reply, RequestContract, RequestRefusal, ScalarDecoding, StoreTask, StoredReply, TaskSpawner,
    Template, WireDecoding, idempotency_key, request_fingerprint,
};
use serde_json::json;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

const TEXT: WireDecoding = WireDecoding::One(ScalarDecoding::Text);
const PATH: &str = "/v1/tasks";
const LIFETIME: Duration = Duration::from_secs(86_400);
const NO_RECORD: [Option<u16>; 0] = [];
const NO_CALL: [Call; 0] = [];

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object {
        members: &[],
        merge: None,
    },
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static IN_PROGRESS: ErrorContract = ErrorContract::new("api.inProgress", 409, "conflict");
static KEY_REUSED: ErrorContract = ErrorContract::new("api.keyReused", 422, "invalid");
static API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &INTERNAL);
static CREATE_TASK: OperationContract = OperationContract::new(
    &API,
    "createTask",
    &FORMAT,
    &[
        RefusalContract::new(RefusalRole::IdempotencyInProgress, &IN_PROGRESS),
        RefusalContract::new(RefusalRole::IdempotencyKeyReused, &KEY_REUSED),
    ],
);
static IDEMPOTENCY: IdempotencyContract = IdempotencyContract {
    operation: &CREATE_TASK,
    method: Method::Post,
    path: PATH,
    key_header: "Idempotency-Key",
    replay_header: "Idempotency-Replayed",
    counted_headers: &["x-source"],
    lifetime: LIFETIME,
};
static REQUEST: RequestContract = RequestContract {
    path: PathTemplate::new(&[PathSegment::Literal("v1"), PathSegment::Literal("tasks")]),
    query: &[ParameterRule::new("title", TEXT)],
    headers: &[
        ParameterRule::new("idempotency-key", TEXT),
        ParameterRule::new("x-source", TEXT),
    ],
    body: None,
};

fn locked<Shared>(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Begin,
    Complete,
    Abandon,
}

struct StoreRecord {
    claim: IdempotencyClaim,
    reply: Option<StoredReply>,
}

/// A store in memory that may stop inside a call, or fail there.
#[derive(Default)]
struct MemoryStore {
    records: Mutex<HashMap<String, StoreRecord>>,
    calls: Mutex<Vec<Call>>,
    held: Mutex<Option<Call>>,
    broken: Mutex<Option<Call>>,
}

impl MemoryStore {
    /// Pending as long as the call is held.
    async fn enter(&self, call: Call) -> Result<(), BoxError> {
        locked(&self.calls).push(call);

        future::poll_fn(|_| {
            if *locked(&self.held) == Some(call) {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;

        if *locked(&self.broken) == Some(call) {
            return Err("the store is down".into());
        }

        Ok(())
    }

    fn hold(&self, call: Option<Call>) {
        *locked(&self.held) = call;
    }

    fn fail(&self, call: Call) {
        *locked(&self.broken) = Some(call);
    }

    fn calls(&self) -> Vec<Call> {
        locked(&self.calls).clone()
    }

    /// The status of each stored reply, none for a record that still runs.
    fn records(&self) -> Vec<Option<u16>> {
        locked(&self.records)
            .values()
            .map(|record| Some(record.reply.as_ref()?.status))
            .collect()
    }

    fn claims(&self) -> Vec<IdempotencyClaim> {
        locked(&self.records)
            .values()
            .map(|record| record.claim.clone())
            .collect()
    }
}

impl IdempotencyStore for MemoryStore {
    async fn begin(&self, claim: &IdempotencyClaim) -> Result<IdempotencyBegin, BoxError> {
        let begun = {
            let mut records = locked(&self.records);

            match records.get(&claim.id.key) {
                Some(record) if record.claim.fingerprint != claim.fingerprint => {
                    IdempotencyBegin::Mismatch
                }
                Some(StoreRecord {
                    reply: Some(reply), ..
                }) => IdempotencyBegin::Replay(reply.clone()),
                Some(_) => IdempotencyBegin::Running,
                None => {
                    let record = StoreRecord {
                        claim: claim.clone(),
                        reply: None,
                    };
                    records.insert(claim.id.key.clone(), record);

                    IdempotencyBegin::Started
                }
            }
        };

        self.enter(Call::Begin).await?;

        Ok(begun)
    }

    async fn complete(&self, claim: &ClaimId, reply: StoredReply) -> Result<(), BoxError> {
        self.enter(Call::Complete).await?;

        if let Some(record) = locked(&self.records)
            .get_mut(&claim.key)
            .filter(|record| record.claim.id == *claim)
        {
            record.reply = Some(reply);
        }

        Ok(())
    }

    async fn abandon(&self, claim: &ClaimId) -> Result<(), BoxError> {
        self.enter(Call::Abandon).await?;
        locked(&self.records).retain(|_, record| record.claim.id != *claim);

        Ok(())
    }
}

/// An app whose executor runs a task only when the test says so.
#[derive(Default)]
struct App {
    store: Arc<MemoryStore>,
    tasks: Arc<Mutex<Vec<StoreTask>>>,
}

impl App {
    fn spawner(&self) -> TaskSpawner {
        let tasks = Arc::clone(&self.tasks);

        TaskSpawner::new(move |task| locked(&tasks).push(task))
    }

    fn claim(
        &self,
        request: &DecodedRequest,
    ) -> impl Future<Output = Result<Claimed<MemoryStore>, Failure>> {
        IDEMPOTENCY.claim(request, None, Arc::clone(&self.store), self.spawner())
    }

    /// The guard of a request that starts now.
    fn start(&self, request: &DecodedRequest) -> Option<IdempotencyGuard<MemoryStore>> {
        match finished(self.claim(request))? {
            Ok(Claimed::Started(guard)) => Some(guard),
            Ok(Claimed::Replay(_)) | Err(_) => None,
        }
    }

    /// The status of a request that does not start.
    fn refusal(&self, request: &DecodedRequest) -> Option<u16> {
        let failure = finished(self.claim(request))?.err()?;

        Some(CREATE_TASK.failure_reply(failure).reply.status())
    }

    fn replay(&self, request: &DecodedRequest) -> Option<Reply> {
        match finished(self.claim(request))? {
            Ok(Claimed::Replay(reply)) => Some(reply),
            Ok(Claimed::Started(_)) | Err(_) => None,
        }
    }

    /// Settles a reply with the executor running, and says whether that ended.
    fn settle(&self, guard: IdempotencyGuard<MemoryStore>, reply: &Reply) -> bool {
        let mut settling = pin!(guard.settle(reply));

        if poll_once(settling.as_mut()).is_ready() {
            return true;
        }

        self.run_tasks();

        poll_once(settling).is_ready()
    }

    /// Runs the tasks spawned so far and counts them.
    fn run_tasks(&self) -> usize {
        let tasks: Vec<StoreTask> = locked(&self.tasks).drain(..).collect();

        tasks.into_iter().filter_map(finished).count()
    }
}

fn poll_once<Answer: Future>(future: Pin<&mut Answer>) -> Poll<Answer::Output> {
    future.poll(&mut Context::from_waker(Waker::noop()))
}

/// The output of a future that never waits; none when it does, and it is then cancelled.
fn finished<Answer: Future>(future: Answer) -> Option<Answer::Output> {
    match poll_once(pin!(future)) {
        Poll::Ready(output) => Some(output),
        Poll::Pending => None,
    }
}

fn request(key: Option<&str>, title: &str) -> Result<DecodedRequest, RequestRefusal> {
    let mut headers = Headers::from_iter([("x-source", "mobile")]);
    headers.extend(key.map(|key| ("Idempotency-Key", key)));

    REQUEST
        .open(PATH, &format!("title={title}"), &headers)?
        .decode_body(b"")
}

fn reply(status: u16, headers: &[(&str, &str)]) -> Result<Reply, Failure> {
    EmptyResponse::new(status).reply(Headers::from_iter(headers.iter().copied()))
}

fn fields(reply: &Reply) -> Vec<(String, String)> {
    reply
        .headers()
        .iter()
        .map(|(name, value)| (name.to_owned(), String::from_utf8_lossy(value).into_owned()))
        .collect()
}

#[test]
fn a_retry_gets_the_reply_of_the_first_request_marked_as_a_replay() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let guard = app.start(&request).expect("the first request");
    let created = reply(
        201,
        &[("location", "/v1/tasks/t1"), ("idempotency-replayed", "no")],
    );

    assert!(app.settle(guard, &created.unwrap()));

    let replay = app.replay(&request).expect("a replay");

    assert_eq!(replay.status(), 201);
    assert_eq!(
        fields(&replay),
        [
            ("location".to_owned(), "/v1/tasks/t1".to_owned()),
            ("idempotency-replayed".to_owned(), "true".to_owned()),
        ]
    );
    assert_eq!(
        app.store.calls(),
        [Call::Begin, Call::Complete, Call::Begin],
        "a replay releases nothing"
    );
}

#[test]
fn a_replayed_refusal_is_not_marked() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let guard = app.start(&request).expect("the first request");

    assert!(app.settle(guard, &reply(409, &[("x-reason", "full")]).unwrap()));

    let replay = app.replay(&request).expect("a replay");

    assert_eq!(replay.status(), 409);
    assert_eq!(
        fields(&replay),
        [("x-reason".to_owned(), "full".to_owned())]
    );
}

#[test]
fn a_key_in_use_is_refused_and_stays_its_owner_s() {
    let app = App::default();
    let first = request(Some("k1"), "Plan").unwrap();
    let guard = app.start(&first).expect("the first request");

    assert_eq!(app.refusal(&first), Some(409), "it still runs");
    assert_eq!(
        app.refusal(&request(Some("k1"), "Other").unwrap()),
        Some(422),
        "another request"
    );
    assert_eq!(app.run_tasks(), 0);
    assert_eq!(app.store.records(), [None]);

    assert!(app.settle(guard, &reply(204, &[]).unwrap()));
    assert_eq!(app.store.records(), [Some(204)]);
}

#[test]
fn a_claim_names_its_request_and_its_owner() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let principal = json!({ "id": "u_1" });
    let caller = Caller {
        identity: "user",
        principal: &principal,
    };
    let mut owners = Vec::new();

    for _ in 0..2 {
        let started = finished(IDEMPOTENCY.claim(
            &request,
            Some(caller),
            Arc::clone(&app.store),
            app.spawner(),
        ));
        let claims = app.store.claims();
        let [claim] = claims.as_slice() else {
            panic!("one record, not {claims:?}");
        };

        assert_eq!(
            claim.id.key,
            idempotency_key(&IdempotencyKeyParts {
                api: "tasks",
                operation: "createTask",
                identity: Some("user"),
                principal: Some(&principal),
                client_key: "k1",
            })
        );
        assert_eq!(
            claim.fingerprint,
            request_fingerprint(Method::Post, PATH, &request, &["x-source"])
        );
        assert_eq!(
            (claim.lifetime, claim.api, claim.operation),
            (LIFETIME, "tasks", "createTask")
        );

        owners.push(claim.id.owner.clone());
        drop(started);
        app.run_tasks();
    }

    for owner in &owners {
        assert_eq!(owner.len(), 32, "owner {owner}");
        assert!(owner.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    assert_ne!(owners[0], owners[1]);
}

#[test]
fn a_reply_is_kept_or_its_key_released_by_its_status() {
    let no_store: &[(&str, &str)] = &[
        ("cache-control", "private"),
        ("Cache-Control", "a, No-Store"),
    ];
    let private: &[(&str, &str)] = &[("cache-control", "private, no-storey")];

    for (status, headers, kept) in [
        (200, private, true),
        (200, no_store, true),
        (303, no_store, true),
        (400, private, true),
        (499, private, true),
        (400, no_store, false),
        (499, no_store, false),
        (500, private, false),
        (503, private, false),
    ] {
        let app = App::default();
        let guard = app
            .start(&request(Some("k1"), "Plan").unwrap())
            .expect("a guard");

        assert!(app.settle(guard, &reply(status, headers).unwrap()));

        let expected = if kept { vec![Some(status)] } else { Vec::new() };

        assert_eq!(app.store.records(), expected, "{status} {headers:?}");
        assert_eq!(app.store.calls().len(), 2, "{status} {headers:?}");
        assert_eq!(app.run_tasks(), 0, "{status} {headers:?}");
    }
}

#[test]
fn a_release_ends_before_the_refusal_goes_out() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let guard = app.start(&request).expect("a guard");

    assert_eq!(finished(guard.release()), Some(()));
    assert_eq!(app.store.records(), NO_RECORD, "no task to wait for");
    assert!(app.start(&request).is_some(), "a retry is checked again");
}

#[test]
fn a_request_cancelled_while_it_claims_releases_what_it_may_have_recorded() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    app.store.hold(Some(Call::Begin));

    assert!(finished(app.claim(&request)).is_none(), "it waits");
    assert_eq!(app.store.records(), [None]);

    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.store.records(), NO_RECORD);
}

#[test]
fn a_request_cancelled_or_panicking_in_its_handler_releases_its_key() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();

    drop(app.start(&request).expect("a guard"));

    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.store.records(), NO_RECORD);

    let guard = app.start(&request).expect("a guard");
    let panicked = thread::spawn(move || {
        let _held = guard;
        panic!("the handler panics");
    })
    .join();

    assert!(panicked.is_err());
    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.store.records(), NO_RECORD);
}

#[test]
fn a_request_cancelled_while_it_releases_releases_again() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");
    app.store.hold(Some(Call::Abandon));

    assert_eq!(finished(guard.release()), None, "it waits");
    assert_eq!(app.store.records(), [None]);

    app.store.hold(None);

    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.store.records(), NO_RECORD);
}

#[test]
fn a_request_cancelled_while_its_reply_is_recorded_still_records_it() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");

    assert_eq!(finished(guard.settle(&reply(201, &[]).unwrap())), None);
    assert_eq!(app.store.records(), [None]);

    assert_eq!(app.run_tasks(), 1, "the record, and no release");
    assert_eq!(app.store.records(), [Some(201)]);
    assert_eq!(app.store.calls(), [Call::Begin, Call::Complete]);
}

#[test]
fn a_reply_waits_for_a_task_on_another_thread() {
    let store = Arc::new(MemoryStore::default());
    let spawner = TaskSpawner::new(|task| {
        thread::spawn(|| {
            thread::sleep(Duration::from_millis(20));
            block_on(task)
        });
    });
    let request = request(Some("k1"), "Plan").unwrap();
    let claimed = block_on(IDEMPOTENCY.claim(&request, None, Arc::clone(&store), spawner));
    let Some(Ok(Claimed::Started(guard))) = claimed else {
        panic!("a guard, not {claimed:?}");
    };

    assert_eq!(block_on(guard.settle(&reply(201, &[]).unwrap())), Some(()));
    assert_eq!(store.records(), [Some(201)]);
}

#[test]
fn an_executor_that_drops_its_tasks_holds_no_reply_back() {
    let store = Arc::new(MemoryStore::default());
    let request = request(Some("k1"), "Plan").unwrap();
    let claimed =
        finished(IDEMPOTENCY.claim(&request, None, Arc::clone(&store), TaskSpawner::new(drop)));
    let Some(Ok(Claimed::Started(guard))) = claimed else {
        panic!("a guard, not {claimed:?}");
    };

    let log = Log::default();
    let created = reply(201, &[]).unwrap();
    let settled =
        tracing::subscriber::with_default(log.clone(), || finished(guard.settle(&created)));

    assert_eq!(settled, Some(()));
    assert_eq!(store.records(), [None], "the handler ran: never released");
    assert_eq!(store.calls(), [Call::Begin]);
    assert_logged(&log, "ended early");
}

#[test]
fn a_store_that_fails_to_claim_is_the_api_s_500_and_keeps_no_claim() {
    let app = App::default();
    app.store.fail(Call::Begin);

    let claimed = finished(app.claim(&request(Some("k1"), "Plan").unwrap()));
    let Some(Err(failure)) = claimed else {
        panic!("a failure, not {claimed:?}");
    };
    let answer = CREATE_TASK.failure_reply(failure);

    assert_eq!(answer.reply.status(), 500);
    assert_eq!(
        answer.unexpected.map(|cause| cause.to_string()).as_deref(),
        Some("the store is down")
    );
    assert_eq!(app.store.records(), NO_RECORD);
    assert_eq!(app.run_tasks(), 0, "released before the reply");
}

#[test]
fn a_store_that_fails_to_record_a_reply_is_logged_and_releases_nothing() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");
    app.store.fail(Call::Complete);

    let log = Log::default();
    let created = reply(201, &[]).unwrap();

    tracing::subscriber::with_default(log.clone(), || assert!(app.settle(guard, &created)));

    assert_eq!(app.store.records(), [None]);
    assert_eq!(app.run_tasks(), 0);
    assert_logged(&log, "failed to record a reply");
}

#[test]
fn a_store_that_fails_to_release_a_claim_is_logged_once() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");
    app.store.fail(Call::Abandon);

    let log = Log::default();

    tracing::subscriber::with_default(log.clone(), || {
        assert_eq!(finished(guard.release()), Some(()));
    });

    assert_eq!(app.run_tasks(), 0);
    assert_logged(&log, "failed to release a claim");
}

#[test]
fn a_request_without_a_key_calls_no_store() {
    let app = App::default();
    let request = request(None, "Plan").unwrap();

    let guard = app.start(&request).expect("a guard");
    assert!(app.settle(guard, &reply(201, &[]).unwrap()));

    let guard = app.start(&request).expect("a guard");
    assert_eq!(finished(guard.release()), Some(()));

    drop(app.start(&request).expect("a guard"));

    assert_eq!(app.run_tasks(), 0);
    assert_eq!(app.store.calls(), NO_CALL);
}

#[test]
fn a_framework_may_move_the_request_between_threads() {
    fn assert_send<Moved: Send>(_: &Moved) {}

    let app = App::default();
    let request = request(None, "Plan").unwrap();
    let created = reply(201, &[]).unwrap();

    assert_send(&IDEMPOTENCY.claim(&request, None, Arc::clone(&app.store), app.spawner()));
    assert_send(&app.start(&request).expect("a guard").settle(&created));
    assert_send(&app.start(&request).expect("a guard").release());
}

#[test]
fn debug_shows_no_value_of_a_stored_reply_nor_of_a_caller() {
    let headers = Headers::from_iter([("set-cookie", "s3cret")]);
    let stored = IdempotencyBegin::Replay(StoredReply::new(200, headers, b"s3cret".to_vec()));
    let principal = json!("s3cret");
    let caller = Caller {
        identity: "user",
        principal: &principal,
    };
    let shown = format!("{stored:?} {caller:?}");

    assert!(
        shown.contains("set-cookie") && shown.contains("user"),
        "{shown}"
    );
    assert!(
        !shown.contains("s3cret") && !shown.contains("115"),
        "{shown}"
    );
}

/// Wakes a thread that waits for a future.
struct WakeThread(Thread);

impl Wake for WakeThread {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// The output of a future; none when no one woke this thread for it in time.
fn block_on<Answer: Future>(future: Answer) -> Option<Answer::Output> {
    let deadline = Instant::now() + LONGEST_WAIT;
    let waker = Waker::from(Arc::new(WakeThread(thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = pin!(future);

    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return Some(output);
        }

        thread::park_timeout(LONGEST_WAIT);

        // Not polled once more: that would hide a wake that never came.
        if Instant::now() >= deadline {
            return None;
        }
    }
}

/// One line per event: the fields, then the message.
#[derive(Clone, Default)]
struct Log {
    lines: Arc<Mutex<Vec<String>>>,
}

#[derive(Default)]
struct LogLine(String);

impl Visit for LogLine {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        // Writing to a text never fails.
        let _ = write!(self.0, "{field}={value:?} ");
    }
}

impl Subscriber for Log {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = LogLine::default();
        event.record(&mut line);

        locked(&self.lines).push(line.0);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// One event, which names the operation.
#[track_caller]
fn assert_logged(log: &Log, message: &str) {
    let lines = locked(&log.lines);

    assert_eq!(lines.len(), 1, "{lines:?}");

    for expected in [message, "api=\"tasks\"", "operation=\"createTask\""] {
        assert!(
            lines.iter().all(|line| line.contains(expected)),
            "{lines:?}"
        );
    }
}
