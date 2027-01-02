//! The claim of a request on its idempotency key, however the request ends.

mod event_log;

use std::collections::HashMap;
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
    ObjectTemplate, OperationContract, ParameterRule, PathSegment, PathTemplate, RefusalContract,
    RefusalRole, Reply, RequestContract, RequestRefusal, ScalarDecoding, StoreTask, StoredReply,
    TaskSpawner, Template, WireDecoding, idempotency_key, request_fingerprint,
};
use serde_json::json;

use event_log::Log;

const TEXT: WireDecoding = WireDecoding::One(ScalarDecoding::Text);
const PATH: &str = "/v1/tasks";
const LIFETIME: Duration = Duration::from_secs(86_400);
const NO_RECORD: [Option<u16>; 0] = [];
const NO_CALL: [Call; 0] = [];

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[])),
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
static IDEMPOTENCY: IdempotencyContract = IdempotencyContract::new(
    &CREATE_TASK,
    Method::Post,
    PATH,
    "Idempotency-Key",
    "Idempotency-Replayed",
    LIFETIME,
)
.with_counted_headers(&["x-source"]);
static REQUEST: RequestContract = RequestContract::new(PathTemplate::new(&[
    PathSegment::Literal("v1"),
    PathSegment::Literal("tasks"),
]))
.with_query(&[ParameterRule::new("title", TEXT)])
.with_headers(&[
    ParameterRule::new("idempotency-key", TEXT),
    ParameterRule::new("x-source", TEXT),
]);

fn locked<Shared>(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn pending_while(is_held: impl Fn() -> bool) {
    future::poll_fn(|_| {
        if is_held() {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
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

impl StoreRecord {
    fn running(claim: IdempotencyClaim) -> Self {
        Self { claim, reply: None }
    }
}

/// A store in memory that may stop inside a call, or fail there.
///
/// A `begin` that stops there has recorded its claim, except on a slow network: the statement is then on its way,
/// and lands even when no one waits for it any more.
#[derive(Default)]
struct MemoryStore {
    is_network_slow: bool,
    in_flight: Mutex<Option<IdempotencyClaim>>,
    records: Mutex<HashMap<String, StoreRecord>>,
    calls: Mutex<Vec<Call>>,
    held: Mutex<Option<Call>>,
    broken: Mutex<Option<Call>>,
}

impl MemoryStore {
    /// Pending as long as the call is held.
    async fn enter(&self, call: Call) -> Result<(), BoxError> {
        locked(&self.calls).push(call);

        pending_while(|| *locked(&self.held) == Some(call)).await;

        if *locked(&self.broken) == Some(call) {
            return Err("the store is down".into());
        }

        Ok(())
    }

    /// Records the claim that was on its way.
    fn land(&self) {
        if let Some(claim) = locked(&self.in_flight).take() {
            locked(&self.records).insert(claim.id.key.clone(), StoreRecord::running(claim));
        }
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

    /// Changes the status of each stored reply, as a store that reads its records wrong does.
    fn corrupt(&self, status: u16) {
        for reply in locked(&self.records)
            .values_mut()
            .filter_map(|record| record.reply.as_mut())
        {
            reply.status = status;
        }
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
        if self.is_network_slow {
            locked(&self.calls).push(Call::Begin);
            *locked(&self.in_flight) = Some(claim.clone());
            pending_while(|| locked(&self.in_flight).is_some()).await;

            return Ok(IdempotencyBegin::Started);
        }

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
                    records.insert(claim.id.key.clone(), StoreRecord::running(claim.clone()));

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

    /// The answer to a claim with the executor running; none when the store holds it.
    fn claimed(&self, request: &DecodedRequest) -> Option<Result<Claimed<MemoryStore>, Failure>> {
        self.run_with(self.claim(request))
    }

    /// The guard of a request that starts now.
    fn start(&self, request: &DecodedRequest) -> Option<IdempotencyGuard<MemoryStore>> {
        match self.claimed(request)? {
            Ok(Claimed::Started(guard)) => Some(guard),
            Ok(Claimed::Replay(_)) | Err(_) => None,
        }
    }

    /// The status of a request that does not start.
    fn refusal(&self, request: &DecodedRequest) -> Option<u16> {
        let failure = self.claimed(request)?.err()?;

        Some(CREATE_TASK.failure_reply(failure).reply.status())
    }

    fn replay(&self, request: &DecodedRequest) -> Option<Reply> {
        match self.claimed(request)? {
            Ok(Claimed::Replay(reply)) => Some(reply),
            Ok(Claimed::Started(_)) | Err(_) => None,
        }
    }

    /// Settles a reply with the executor running, and says whether that ended.
    fn settle(&self, guard: IdempotencyGuard<MemoryStore>, reply: &Reply) -> bool {
        self.run_with(guard.settle(reply)).is_some()
    }

    /// The output of a future that waits for one round of tasks at most.
    fn run_with<Answer: Future>(&self, future: Answer) -> Option<Answer::Output> {
        let mut future = pin!(future);

        if let Poll::Ready(output) = poll_once(future.as_mut()) {
            return Some(output);
        }

        self.run_tasks();

        match poll_once(future) {
            Poll::Ready(output) => Some(output),
            Poll::Pending => None,
        }
    }

    /// Runs the tasks spawned so far and counts those that end; the others stay with the executor.
    fn run_tasks(&self) -> usize {
        let tasks: Vec<StoreTask> = locked(&self.tasks).drain(..).collect();
        let task_count = tasks.len();
        let waiting: Vec<StoreTask> = tasks
            .into_iter()
            .filter_map(|mut task| poll_once(task.as_mut()).is_pending().then_some(task))
            .collect();
        let ended_count = task_count - waiting.len();

        locked(&self.tasks).extend(waiting);

        ended_count
    }
}

fn poll_once<Answer: Future + ?Sized>(future: Pin<&mut Answer>) -> Poll<Answer::Output> {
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
fn a_declared_error_of_the_handler_is_kept_and_an_unexpected_one_releases_the_claim() {
    static FULL: ErrorContract = ErrorContract::new("api.full", 409, "full");

    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let settle = |outcome| {
        let guard = app.start(&request).expect("a request that runs");

        app.run_with(guard.settle_outcome(&CREATE_TASK, outcome))
            .expect("a settled claim")
    };

    let failure = settle(Err(Failure::unexpected("the disk is full"))).unwrap_err();

    assert_eq!(app.store.calls(), [Call::Begin, Call::Abandon]);
    assert_eq!(
        unexpected_cause(failure).as_deref(),
        Some("the disk is full")
    );

    let refusal = settle(Err(Failure::declared(&FULL))).unwrap();

    assert_eq!(refusal.status(), 409);
    assert_eq!(app.store.records(), [Some(409)]);
    assert_eq!(app.replay(&request).unwrap().body(), refusal.body());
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
    let caller = Caller::new("user", &principal);
    let mut owners = Vec::new();

    for _ in 0..2 {
        let started = app.run_with(IDEMPOTENCY.claim(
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
            idempotency_key(
                &IdempotencyKeyParts::new("tasks", "createTask", "k1")
                    .with_identity("user")
                    .with_principal(&principal)
            )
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
fn a_request_cancelled_while_it_claims_releases_its_claim_after_the_store_recorded_it() {
    for is_network_slow in [false, true] {
        let app = App {
            store: Arc::new(MemoryStore {
                is_network_slow,
                ..MemoryStore::default()
            }),
            ..App::default()
        };
        let request = request(Some("k1"), "Plan").unwrap();
        app.store.hold(Some(Call::Begin));

        assert!(app.claimed(&request).is_none(), "it waits");

        app.run_tasks();
        app.store.hold(None);
        app.store.land();

        while app.run_tasks() > 0 {}

        assert_eq!(
            app.store.records(),
            NO_RECORD,
            "slow network: {is_network_slow}"
        );
        assert_eq!(
            app.store.calls(),
            [Call::Begin, Call::Abandon],
            "slow network: {is_network_slow}"
        );
    }
}

#[test]
fn a_request_cancelled_before_it_reads_its_claim_releases_it() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let mut claiming = Box::pin(app.claim(&request));

    assert!(poll_once(claiming.as_mut()).is_pending());
    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.store.records(), [None]);

    drop(claiming);

    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.store.records(), NO_RECORD);
}

#[test]
fn a_cancelled_retry_leaves_the_claim_of_the_first_request() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let guard = app.start(&request).expect("the first request");

    assert!(finished(app.claim(&request)).is_none(), "it waits");
    assert_eq!(app.run_tasks(), 1);
    assert_eq!(app.run_tasks(), 0, "nothing to release");
    assert_eq!(app.store.records(), [None]);

    assert!(app.settle(guard, &reply(204, &[]).unwrap()));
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
fn a_request_cancelled_while_its_outcome_is_awaited_still_records_it() {
    let app = App::default();
    let request = request(Some("k1"), "Plan").unwrap();
    let guard = app.start(&request).expect("a guard");
    let created = reply(201, &[]).unwrap();
    let settling = guard.settle_in_task(&CREATE_TASK, async move { Ok(created) });

    assert!(finished(settling).is_none(), "it waits");
    assert_eq!(app.store.records(), [None]);
    assert_eq!(app.refusal(&request), Some(409), "its retry");

    // The outcome, then the record, then the end of the first.
    for _ in 0..3 {
        app.run_tasks();
    }

    assert_eq!(app.store.records(), [Some(201)]);
    assert_eq!(
        app.store.calls(),
        [Call::Begin, Call::Begin, Call::Complete]
    );
}

#[test]
fn an_outcome_that_fails_in_its_task_releases_the_key() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");
    let outcome = async { Err(Failure::unexpected("the rights are gone")) };
    let settled = app.run_with(guard.settle_in_task(&CREATE_TASK, outcome));
    let Some(Err(failure)) = settled else {
        panic!("a failure, not {settled:?}");
    };

    assert_eq!(
        unexpected_cause(failure).as_deref(),
        Some("the rights are gone")
    );
    assert_eq!(app.store.calls(), [Call::Begin, Call::Abandon]);
}

#[test]
fn a_failure_no_request_waits_for_is_logged_in_the_span_of_its_request() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");
    let outcome = async { Err(Failure::unexpected("the rights are gone")) };
    let log = Log::default();

    log.capture(|| {
        tracing::info_span!("http_request").in_scope(|| {
            assert!(finished(guard.settle_in_task(&CREATE_TASK, outcome)).is_none());
        });

        // The executor runs the task outside the span.
        app.run_tasks();
    });

    assert_eq!(app.store.calls(), [Call::Begin, Call::Abandon]);
    assert_logged(&log, "the rights are gone");
    assert_logged(&log, "span=http_request");
}

#[test]
fn an_executor_that_drops_an_outcome_gives_the_api_s_500_and_keeps_the_claim() {
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");
    let created = reply(201, &[]).unwrap();
    let mut settling = pin!(guard.settle_in_task(&CREATE_TASK, async move { Ok(created) }));

    assert!(poll_once(settling.as_mut()).is_pending());

    locked(&app.tasks).clear();

    let Poll::Ready(Err(failure)) = poll_once(settling) else {
        panic!("no failure");
    };

    assert!(unexpected_cause(failure).is_some_and(|cause| cause.contains("ended early")));
    assert_eq!(app.run_tasks(), 0);
    assert_eq!(
        app.store.calls(),
        [Call::Begin],
        "the handler ran: never released"
    );
}

/// The cause of a failure the client is not told of.
fn unexpected_cause(failure: Failure) -> Option<String> {
    CREATE_TASK
        .failure_reply(failure)
        .unexpected
        .map(|cause| cause.to_string())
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
    let app = App::default();
    let guard = app
        .start(&request(Some("k1"), "Plan").unwrap())
        .expect("a guard");

    let log = Log::default();
    let created = reply(201, &[]).unwrap();
    let settled = log.capture(|| {
        let mut settling = pin!(guard.settle(&created));
        assert!(poll_once(settling.as_mut()).is_pending());

        locked(&app.tasks).clear();

        poll_once(settling).is_ready()
    });

    assert!(settled);
    assert_eq!(
        app.store.records(),
        [None],
        "the handler ran: never released"
    );
    assert_eq!(app.store.calls(), [Call::Begin]);
    assert_logged(&log, "ended early");
}

#[test]
fn an_executor_that_drops_a_claim_gives_the_api_s_500() {
    let store = Arc::new(MemoryStore::default());
    let request = request(Some("k1"), "Plan").unwrap();
    let claimed =
        finished(IDEMPOTENCY.claim(&request, None, Arc::clone(&store), TaskSpawner::new(drop)));
    let Some(Err(failure)) = claimed else {
        panic!("a failure, not {claimed:?}");
    };
    let answer = CREATE_TASK.failure_reply(failure);

    assert_eq!(answer.reply.status(), 500);
    assert!(
        answer
            .unexpected
            .is_some_and(|cause| cause.to_string().contains("ended early"))
    );
    assert_eq!(store.records(), NO_RECORD);
}

#[test]
fn a_key_header_the_request_does_not_declare_as_a_text_is_the_api_s_500() {
    static AS_NUMBER: [ParameterRule; 1] = [ParameterRule::new(
        "idempotency-key",
        WireDecoding::One(ScalarDecoding::Number),
    )];
    static AS_LIST: [ParameterRule; 1] = [ParameterRule::new(
        "idempotency-key",
        WireDecoding::CommaList(ScalarDecoding::Text),
    )];
    let path = PathTemplate::new(&[PathSegment::Literal("v1"), PathSegment::Literal("tasks")]);

    for header_rules in [&[] as &'static [ParameterRule], &AS_NUMBER, &AS_LIST] {
        for sent in [None, Some(("idempotency-key", "12"))] {
            let app = App::default();
            let request = RequestContract::new(path)
                .with_headers(header_rules)
                .open(PATH, "", &Headers::from_iter(sent))
                .unwrap()
                .decode_body(b"")
                .unwrap();
            let claimed = app.claimed(&request);
            let Some(Err(failure)) = claimed else {
                panic!("a failure, not {claimed:?} for {header_rules:?} and {sent:?}");
            };
            let answer = CREATE_TASK.failure_reply(failure);

            assert_eq!(answer.reply.status(), 500);
            assert!(
                answer
                    .unexpected
                    .is_some_and(|cause| cause.to_string().contains("'Idempotency-Key'"))
            );
            assert_eq!(app.store.calls(), NO_CALL);
        }
    }
}

#[test]
fn a_store_that_fails_to_claim_is_the_api_s_500_and_keeps_no_claim() {
    let app = App::default();
    app.store.fail(Call::Begin);

    let claimed = app.claimed(&request(Some("k1"), "Plan").unwrap());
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
fn a_stored_status_no_reply_is_kept_with_is_the_api_s_500() {
    let request = request(Some("k1"), "Plan").unwrap();

    for (status, answered) in [
        (0, None),
        (199, None),
        (200, Some(200)),
        (499, Some(499)),
        (500, None),
        (999, None),
    ] {
        let app = App::default();
        let guard = app.start(&request).expect("the first request");

        assert!(app.settle(guard, &reply(201, &[]).unwrap()));

        app.store.corrupt(status);

        let Some(claimed) = app.claimed(&request) else {
            panic!("the claim of {status} never ends");
        };

        match claimed {
            Ok(Claimed::Replay(replay)) => assert_eq!(Some(replay.status()), answered),
            Ok(Claimed::Started(guard)) => panic!("a second run, {guard:?}, for {status}"),
            Err(failure) => {
                let answer = CREATE_TASK.failure_reply(failure);
                let cause = answer.unexpected.expect("a cause").to_string();

                assert_eq!((answer.reply.status(), answered), (500, None));
                assert!(cause.contains(&format!("status {status}")), "{cause}");
            }
        }

        assert_eq!(app.store.records().len(), 1, "the record of {status} stays");
    }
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

    log.capture(|| assert!(app.settle(guard, &created)));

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

    log.capture(|| {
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
    let caller = Caller::new("user", &principal);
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

/// One event, which names the operation.
#[track_caller]
fn assert_logged(log: &Log, message: &str) {
    let lines = log.lines();

    assert_eq!(lines.len(), 1, "{lines:?}");

    for expected in [message, "api=\"tasks\"", "operation=\"createTask\""] {
        assert!(
            lines.iter().all(|line| line.contains(expected)),
            "{lines:?}"
        );
    }
}
