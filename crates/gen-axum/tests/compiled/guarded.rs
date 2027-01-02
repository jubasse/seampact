//! Compiled by `router_module.rs` beside the generated modules: an app whose hooks resolve scopes and decide
//! rights and rules, and whose store keeps the replies of its idempotent operations.

use std::collections::BTreeMap;
use std::error::Error;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request};
use seampact_axum::Options;
use seampact_runtime::{
    Authentication, Decision, FieldDirection, Purpose, RequestPart, ScopeResolution,
    ThrottleBucket, UnexpectedError, Violation,
};
use serde_json::{Value, json};
use served_api::guarded::handlers::*;
use served_api::guarded::hooks::*;
use served_api::guarded::operations::*;
use served_api::guarded::router::router;
use served_api::guarded::rules::{InputRuleResult, TasksInputRules};
use served_api::guarded::schemas::{
    ApiForbiddenParams, ApiRateLimitedParams, Channel, Estimate, Role, Task, TaskBoard,
    TaskSearchResult, TaskState, UserPrincipal,
};
use tokio::sync::Notify;
use tower::ServiceExt;

mod gone_client;
mod store;

use store::{MemoryStore, add, copy_of};

const CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-000000000001";
const HIDDEN_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000ff";
/// The hook cannot tell what it is.
const UNREADABLE_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000ee";
/// The caller may read it, and has no role in it.
const READ_ONLY_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000aa";
/// The hook cannot tell the caller's roles in it.
const ROLELESS_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000bb";
/// The caller is an editor in it, and no owner.
const EDITED_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000cc";
const TASK: &str = "/tasks/20000000-0000-4000-8000-000000000002";
/// Another user's.
const FOREIGN_TASK: &str = "/tasks/20000000-0000-4000-8000-0000000000aa";
/// The caller may change it, and neither change nor see its effort.
const PLANNED_TASK: &str = "/tasks/20000000-0000-4000-8000-0000000000cc";
/// The hook cannot tell who may change or see its effort.
const EFFORTLESS_TASK: &str = "/tasks/20000000-0000-4000-8000-0000000000bb";
/// The hook that tells who sees its effort waits.
const AWAITED_TASK: &str = "/tasks/20000000-0000-4000-8000-0000000000dd";
/// The same hook panics.
const PANICKING_TASK: &str = "/tasks/20000000-0000-4000-8000-0000000000ee";
const HIDDEN_TASK: &str = "/tasks/20000000-0000-4000-8000-0000000000ff";
const WORKSPACE: &str = "/v1/workspaces/30000000-0000-4000-8000-000000000001";
const HIDDEN_WORKSPACE: &str = "/v1/workspaces/30000000-0000-4000-8000-0000000000ff";
const READ_ONLY: &str = "the read-only channel";
const ROLELESS: &str = "the roleless channel";
const EDITED: &str = "the edited channel";
const ADA: &str = "00000000-0000-4000-8000-000000000001";
/// A caller who has a team.
const GRACE: &str = "00000000-0000-4000-8000-000000000003";
/// A caller who may see the effort of no task.
const EFFORTLESS: &str = "00000000-0000-4000-8000-000000000004";
/// A caller whose bucket is full.
const THROTTLED: &str = "00000000-0000-4000-8000-000000000029";
/// A caller whose bucket the app cannot read.
const UNCOUNTED: &str = "00000000-0000-4000-8000-000000000050";

/// The title of a change whose task has an effort.
const WEIGHED: &str = "Weighed";
const EFFORT: i64 = 4321;

type TestResult = Result<(), Box<dyn Error>>;

/// What the app and the test share.
#[derive(Default)]
struct Shared {
    /// What the hooks that follow the authentication were asked, and the failures the last one heard.
    asked: Mutex<Vec<String>>,
    /// The buckets the throttle rule was asked with.
    buckets: Mutex<Vec<ThrottleBucket>>,
    /// The titles the handlers were given.
    handled: Mutex<Vec<String>>,
    /// Told when a handler or a hook waits.
    waits: Notify,
    /// Lets the one that waits go on.
    goes_on: Notify,
}

struct App {
    shared: Arc<Shared>,
}

/// The app's value of a channel, which borrows nothing.
#[derive(Clone)]
struct Membership {
    channel_name: String,
}

#[derive(Clone)]
struct Workspace {
    name: String,
}

impl ChannelsEndpoints for App {
    type ChannelScope = Membership;
    type WorkspaceScope = Workspace;

    async fn get_channel(
        &self,
        context: GetChannelContext<Membership>,
        input: GetChannelInput,
    ) -> Result<GetChannelResult, GetChannelErrors> {
        assert_eq!(context.principal.user_id, ADA);

        Ok(Channel {
            channel_id: input.path.channel_id,
            name: context.channel_scope.channel_name,
        }
        .into())
    }

    async fn llllllllllllllllllllllllllllllllllllllllllllllllllllllllllll(
        &self,
        context: LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllContext<
            Workspace,
            Membership,
        >,
        input: LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllInput,
    ) -> Result<
        LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllResult,
        LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllErrors,
    > {
        let workspace = context.workspace_scope.name;
        let channel = context.channel_scope.channel_name;

        Ok(Channel {
            channel_id: input.path.channel_id,
            name: format!("{channel} of {workspace}"),
        }
        .into())
    }
}

/// The task the handlers answer.
fn task(task_id: String, title: String) -> Task {
    Task {
        task_id,
        title,
        state: TaskState::Open,
        effort: None,
        version: 2,
        created_at: "2026-01-01T00:00:00Z".to_owned(),
    }
}

/// The same task, with its effort.
fn weighed(task: Task) -> Task {
    Task {
        effort: Some(EFFORT),
        ..task
    }
}

/// A task for each of `ids`, all with an effort.
fn weighed_tasks(ids: Vec<String>) -> Vec<Task> {
    ids.into_iter()
        .map(|id| weighed(task(id, "listed".to_owned())))
        .collect()
}

impl TasksEndpoints for App {
    type ChannelScope = Membership;

    async fn assign_task(
        &self,
        context: AssignTaskContext<Membership>,
        input: AssignTaskInput,
    ) -> Result<AssignTaskResult, AssignTaskErrors> {
        let assignee = input.body.user_id;
        let channel = context.channel_scope.channel_name;

        Ok(task(input.path.task_id, format!("for {assignee} in {channel}")).into())
    }

    async fn get_task(
        &self,
        _: GetTaskContext<Membership>,
        input: GetTaskInput,
    ) -> Result<GetTaskResult, GetTaskErrors> {
        Ok(weighed(task(input.path.task_id, "read".to_owned())).into())
    }

    async fn tally(
        &self,
        _: TallyContext<Membership>,
        input: TallyInput,
    ) -> Result<TallyResult, TallyErrors> {
        Ok(weighed(task(input.path.task_id, "counted".to_owned())).into())
    }

    async fn recount(
        &self,
        _: RecountContext<Membership>,
        input: RecountInput,
    ) -> Result<RecountResult, RecountErrors> {
        let title = format!("counted on page {}", input.path.page);

        Ok(task(input.path.task_id, title).into())
    }

    async fn create_task(
        &self,
        _: CreateTaskContext<Membership>,
        input: CreateTaskInput,
    ) -> Result<CreateTaskResult, CreateTaskErrors> {
        let title = input.body.title;

        add(&self.shared.handled, title.clone());

        match title.as_str() {
            "missing" => return Err(CreateTaskErrors::ApiNotFound),
            "declared 500" => return Err(CreateTaskErrors::ApiInternal),
            "broken" => return Err(CreateTaskErrors::Internal("the tasks are gone".into())),
            "panics" => panic!("no task"),
            "waits" => {
                self.shared.waits.notify_one();
                self.shared.goes_on.notified().await;
            }
            _ => {}
        }

        Ok(task(ADA.to_owned(), title).into())
    }

    async fn import(
        &self,
        _: ImportContext<Membership>,
        input: ImportInput,
    ) -> Result<ImportResult, ImportErrors> {
        Ok(task(ADA.to_owned(), format!("{} imported", input.body.len())).into())
    }

    async fn announce(
        &self,
        _: AnnounceContext,
        input: AnnounceInput,
    ) -> Result<AnnounceResult, AnnounceErrors> {
        add(&self.shared.handled, input.body.title.clone());

        Ok(task(ADA.to_owned(), input.body.title).into())
    }

    async fn mmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmm(
        &self,
        context: MmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmContext,
        input: MmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmInput,
    ) -> Result<
        MmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmResult,
        MmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmErrors,
    > {
        let caller = context.principal.map(|principal| principal.user_id);

        add(&self.shared.handled, format!("of {caller:?}"));

        Ok(task(ADA.to_owned(), input.body.title).into())
    }

    async fn purge_task(
        &self,
        _: PurgeTaskContext<Membership>,
        _: PurgeTaskInput,
    ) -> Result<PurgeTaskResult, PurgeTaskErrors> {
        Ok(PurgeTaskResult::Status204(PurgeTaskResponse204 {}))
    }

    async fn update_task(
        &self,
        _: UpdateTaskContext<Membership>,
        input: UpdateTaskInput,
    ) -> Result<UpdateTaskResult, UpdateTaskErrors> {
        let updated = task(input.path.task_id, "updated".to_owned());

        add(&self.shared.handled, "updated".to_owned());

        Ok(match input.body.title.as_deref() {
            Some(WEIGHED) => weighed(updated).into(),
            _ => updated.into(),
        })
    }

    async fn revise(
        &self,
        _: ReviseContext<Membership>,
        input: ReviseInput,
    ) -> Result<ReviseResult, ReviseErrors> {
        let sent = input.headers.if_match;
        let version = sent
            .parse()
            .map_err(|error| ReviseErrors::Internal(Box::new(error)))?;

        add(&self.shared.handled, format!("over {sent}"));

        Ok(Task {
            version,
            ..task(input.path.task_id, format!("over {sent}"))
        }
        .into())
    }

    async fn wipe(
        &self,
        _: WipeContext<Membership>,
        _: WipeInput,
    ) -> Result<WipeResult, WipeErrors> {
        Ok(WipeResult::Status204(WipeResponse204 {}))
    }

    async fn amend(
        &self,
        _: AmendContext<Membership>,
        input: AmendInput,
    ) -> Result<AmendResult, AmendErrors> {
        Ok(task(input.path.task_id, "amended".to_owned()).into())
    }

    async fn get_tasks_batch(
        &self,
        _: GetTasksBatchContext<Membership>,
        input: GetTasksBatchInput,
    ) -> Result<GetTasksBatchResult, GetTasksBatchErrors> {
        let tasks: BTreeMap<String, Task> = weighed_tasks(input.body.ids)
            .into_iter()
            .map(|task| (task.task_id.clone(), task))
            .collect();

        Ok(tasks.into())
    }

    async fn search_tasks(
        &self,
        _: SearchTasksContext<Membership>,
        input: SearchTasksInput,
    ) -> Result<SearchTasksResult, SearchTasksErrors> {
        let text = input.body.text.unwrap_or_default();
        let items = weighed_tasks(text.split_whitespace().map(str::to_owned).collect());

        Ok(TaskSearchResult { items, total: None }.into())
    }

    async fn review(
        &self,
        _: ReviewContext<Membership>,
        input: ReviewInput,
    ) -> Result<ReviewResult, ReviewErrors> {
        Ok(weighed_tasks(input.body.ids).into())
    }

    async fn reveal(
        &self,
        _: RevealContext<Membership>,
        input: RevealInput,
    ) -> Result<RevealResult, RevealErrors> {
        Ok(weighed_tasks(input.body.ids).into())
    }

    async fn grade(
        &self,
        _: GradeContext<Membership>,
        input: GradeInput,
    ) -> Result<GradeResult, GradeErrors> {
        Ok(weighed_tasks(input.body.ids).into())
    }

    /// A board for each id, with the estimate of that task, then one of no task.
    async fn gather(
        &self,
        _: GatherContext<Membership>,
        input: GatherInput,
    ) -> Result<GatherResult, GatherErrors> {
        let boards: Vec<TaskBoard> = input
            .body
            .ids
            .into_iter()
            .map(|id| TaskBoard {
                estimates: [Some(id), None]
                    .map(|task_id| Estimate {
                        task_id,
                        effort: Some(EFFORT),
                    })
                    .into(),
            })
            .collect();

        Ok(boards.into())
    }
}

/// Takes the token as the user's id, and tells what it was asked.
struct Hooks {
    shared: Arc<Shared>,
}

impl Hooks {
    fn hear(&self, question: String) {
        add(&self.shared.asked, question);
    }
}

/// What the hook of a right tells of why it is asked: nothing when the operation itself asks.
fn asked_member(purpose: Purpose) -> String {
    match purpose {
        Purpose::Field {
            pointer,
            direction: FieldDirection::Input,
        } => format!(" to send {pointer}"),
        Purpose::Field {
            pointer,
            direction: FieldDirection::Output,
        } => format!(" to see {pointer}"),
        _ => String::new(),
    }
}

/// The end of an id, which tells what the app holds of it.
fn ending(id: &str) -> &str {
    id.get(id.len() - 2..).unwrap_or_default()
}

impl TasksHooks for Hooks {
    type ChannelScope = Membership;
    type WorkspaceScope = Workspace;

    fn on_unexpected_error(&self, error: UnexpectedError<'_>) {
        self.hear(format!("failed: {}", error.cause));
    }

    async fn authenticate_user(
        &self,
        request: AuthenticateUser<'_>,
    ) -> Authentication<UserPrincipal, UserDenial> {
        let header = request.request.headers().get("authorization");
        let token = header
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "));

        match token {
            Some(user_id) => Authentication::Authenticated(UserPrincipal {
                user_id: user_id.to_owned(),
                team: (user_id == GRACE).then(|| "red".to_owned()),
            }),
            None => Authentication::Denied(UserDenial::ApiUnauthenticated),
        }
    }

    async fn resolve_workspace(
        &self,
        request: ResolveWorkspace<'_>,
    ) -> ScopeResolution<Workspace, ScopeWorkspaceDenial> {
        self.hear(format!("workspace {}", ending(request.id)));

        match ending(request.id) {
            "ff" => ScopeResolution::Denied(ScopeWorkspaceDenial::ApiNotFound),
            _ => ScopeResolution::Resolved(Workspace {
                name: "the workspace".to_owned(),
            }),
        }
    }

    async fn resolve_channel(
        &self,
        request: ResolveChannel<'_, Workspace>,
    ) -> ScopeResolution<Membership, ScopeChannelDenial> {
        let user = ending(&request.principal.user_id);
        let workspace = request.workspace_scope.map(|scope| scope.name.as_str());

        self.hear(format!(
            "{} channel {} for {user} in {workspace:?}",
            request.operation.starts_with("get"),
            ending(request.id)
        ));

        match ending(request.id) {
            "ff" => ScopeResolution::Denied(ScopeChannelDenial::ApiNotFound),
            "ee" => ScopeResolution::Internal("the members are gone".into()),
            "aa" => ScopeResolution::Resolved(Membership {
                channel_name: READ_ONLY.to_owned(),
            }),
            "bb" => ScopeResolution::Resolved(Membership {
                channel_name: ROLELESS.to_owned(),
            }),
            "cc" => ScopeResolution::Resolved(Membership {
                channel_name: EDITED.to_owned(),
            }),
            _ => ScopeResolution::Resolved(Membership {
                channel_name: "the channel".to_owned(),
            }),
        }
    }

    async fn decide_right_roles(
        &self,
        request: DecideRightRoles<'_, Membership>,
    ) -> Decision<RightRolesDenial> {
        let allowed = &request.params.allowed;
        let member = asked_member(request.purpose);

        self.hear(format!("roles {allowed:?}{member}"));

        match request.channel_scope.channel_name.as_str() {
            EDITED if allowed.contains(&Role::Editor) => Decision::Allow,
            READ_ONLY | EDITED => {
                Decision::Deny(RightRolesDenial::ApiForbidden(ApiForbiddenParams {
                    pointer: None,
                }))
            }
            ROLELESS => Decision::Internal("the roles are gone".into()),
            _ => Decision::Allow,
        }
    }

    async fn decide_rule_recent_auth(
        &self,
        request: DecideRuleRecentAuth<'_, Membership>,
    ) -> Decision<RuleRecentAuthDenial> {
        let intent = request.params.intent;

        self.hear(format!("recentAuth {intent:?} {}", request.proof));

        match request.proof {
            "expired" => Decision::Deny(RuleRecentAuthDenial::ApiReauthenticationRequired),
            _ => Decision::Allow,
        }
    }

    async fn decide_rule_throttle(
        &self,
        request: DecideRuleThrottle<'_, Membership>,
    ) -> Decision<RuleThrottleDenial> {
        self.hear(format!("throttle {}", request.bucket.id));
        add(&self.shared.buckets, request.bucket.clone());

        match request.principal.map(|principal| principal.user_id.as_str()) {
            Some(THROTTLED) => {
                Decision::Deny(RuleThrottleDenial::ApiRateLimited(ApiRateLimitedParams {
                    retry_after_ms: 1500,
                }))
            }
            Some(UNCOUNTED) => Decision::Internal("the counters are gone".into()),
            _ => Decision::Allow,
        }
    }

    async fn decide_right_tasks_see_effort(
        &self,
        request: DecideRightTasksSeeEffort<'_, Membership>,
    ) -> Decision<RightTasksSeeEffortDenial> {
        let task = ending(request.subject_id);

        self.hear(format!("effort {task}{}", asked_member(request.purpose)));

        match task {
            _ if request.principal.user_id == EFFORTLESS => Decision::Deny(
                RightTasksSeeEffortDenial::ApiForbidden(ApiForbiddenParams { pointer: None }),
            ),
            "cc" => Decision::Deny(RightTasksSeeEffortDenial::ApiForbidden(
                ApiForbiddenParams { pointer: None },
            )),
            "bb" => Decision::Internal("the efforts are gone".into()),
            "dd" => {
                self.shared.waits.notify_one();
                self.shared.goes_on.notified().await;

                Decision::Allow
            }
            "ee" => panic!("no effort"),
            _ => Decision::Allow,
        }
    }

    async fn decide_right_tasks_see_estimate(
        &self,
        request: DecideRightTasksSeeEstimate<'_, Membership>,
    ) -> Decision<RightTasksSeeEstimateDenial> {
        let task = request.subject_id.map_or("of no task", ending);

        self.hear(format!("estimate {task}{}", asked_member(request.purpose)));

        if task == "cc" {
            Decision::Deny(RightTasksSeeEstimateDenial::ApiForbidden(
                ApiForbiddenParams { pointer: None },
            ))
        } else {
            Decision::Allow
        }
    }

    async fn decide_right_tasks_update(
        &self,
        request: DecideRightTasksUpdate<'_, Membership>,
    ) -> Decision<RightTasksUpdateDenial> {
        self.hear(format!("update {}", request.subject_id));

        match ending(request.subject_id) {
            "aa" => Decision::Deny(RightTasksUpdateDenial::ApiForbidden(ApiForbiddenParams {
                pointer: None,
            })),
            "ff" => Decision::Deny(RightTasksUpdateDenial::ApiNotFound),
            _ => Decision::Allow,
        }
    }
}

/// Refuses the title `frozen`, and fails on `unruled`.
struct Rules;

impl TasksInputRules for Rules {
    async fn create_task(&self, input: &CreateTaskInput) -> InputRuleResult {
        if input.body.title == "frozen" {
            return Ok(vec![Violation::new(RequestPart::Body, "/title", "frozen")]);
        }

        if input.body.title == "unruled" {
            return Err("the rules are gone".into());
        }

        Ok(Vec::new())
    }
}

struct Answer {
    status: u16,
    headers: HeaderMap,
    /// The body as it was sent.
    text: String,
    /// Null when it is empty.
    body: Value,
    /// What the hooks that follow the authentication were asked since the app started.
    asked: Vec<String>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

/// One running app.
struct Served {
    app: Router,
    shared: Arc<Shared>,
    store: Arc<MemoryStore>,
}

impl Served {
    fn start() -> Result<Self, Box<dyn Error>> {
        let shared = Arc::new(Shared::default());
        let store = Arc::new(MemoryStore::default());
        let app = App {
            shared: Arc::clone(&shared),
        };
        let hooks = Hooks {
            shared: Arc::clone(&shared),
        };
        let app = router(app, hooks, Rules, Arc::clone(&store), Options::new())?;

        Ok(Self { app, shared, store })
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> Result<Answer, Box<dyn Error>> {
        let mut request = Request::builder().method(method).uri(path);

        for (name, value) in headers {
            request = request.header(*name, *value);
        }

        if body.is_some() {
            request = request.header("content-type", "application/json");
        }

        let body = body.map(|body| body.to_string()).unwrap_or_default();
        let request = request.body(Body::from(body))?;
        let response = self.app.clone().oneshot(request).await?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await?;
        let text = String::from_utf8(bytes.to_vec())?;
        let body = if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text)?
        };

        Ok(Answer {
            status,
            headers,
            text,
            body,
            asked: copy_of(&self.shared.asked),
        })
    }

    /// The answer to `ADA`, who creates a task of that title under one key.
    async fn create(&self, title: &str) -> Result<Answer, Box<dyn Error>> {
        self.create_in(CHANNEL, json!({ "title": title })).await
    }

    async fn create_in(&self, channel: &str, body: Value) -> Result<Answer, Box<dyn Error>> {
        let bearer = bearer(ADA);
        let headers = [("authorization", bearer.as_str()), KEY];

        self.send("POST", &format!("{channel}/tasks"), &headers, Some(body))
            .await
    }

    /// The titles the handlers were given.
    fn handled(&self) -> Vec<String> {
        copy_of(&self.shared.handled)
    }

    fn store_calls(&self) -> Vec<&'static str> {
        copy_of(&self.store.calls)
    }

    /// The key of each claim, which every retry of a request has.
    fn claimed_keys(&self) -> Vec<String> {
        copy_of(&self.store.claims)
            .into_iter()
            .map(|claim| claim.id.key)
            .collect()
    }
}

const KEY: (&str, &str) = ("idempotency-key", "k-1");

fn bearer(user_id: &str) -> String {
    format!("Bearer {user_id}")
}

/// The answer to one request of `ADA`, through an app of its own.
async fn answer(method: &str, path: &str, body: Option<Value>) -> Result<Answer, Box<dyn Error>> {
    answer_with(method, path, &[], body).await
}

/// The answer to one request of `ADA` with `headers`, through an app of its own.
async fn answer_with(
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Result<Answer, Box<dyn Error>> {
    let bearer = bearer(ADA);
    let mut sent = vec![("authorization", bearer.as_str()), KEY];

    sent.extend(headers);

    Served::start()?.send(method, path, &sent, body).await
}

/// Asserts the status of an answer, the code of its error, and the only issue of a refused input.
fn assert_refused(answer: &Answer, status: u16, code: &str, issue: Option<Value>) {
    let body = &answer.body;

    assert_eq!(
        (answer.status, &body["code"]),
        (status, &json!(code)),
        "{body}"
    );
    assert_eq!(
        body.get("issues").cloned(),
        issue.map(|issue| json!([issue])),
        "{body}"
    );
}

#[tokio::test]
async fn the_handler_is_given_the_scope() -> TestResult {
    let answer = answer("GET", CHANNEL, None).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body["name"], "the channel");
    assert_eq!(answer.asked, ["true channel 01 for 01 in None"]);

    Ok(())
}

#[tokio::test]
async fn a_hidden_scope_is_the_404() -> TestResult {
    let answer = answer("GET", HIDDEN_CHANNEL, None).await?;

    assert_refused(&answer, 404, "api.not_found", None);

    Ok(())
}

#[tokio::test]
async fn a_wrong_scope_id_is_refused_before_its_hook() -> TestResult {
    let answer = answer("GET", "/v1/channels/general?extra=1", None).await?;
    let issue = json!({ "pointer": "/channelId", "rule": "format" });

    assert_refused(&answer, 400, "api.schema_invalid", Some(issue));
    assert_eq!(answer.asked, [""; 0]);

    Ok(())
}

#[tokio::test]
async fn another_wrong_input_is_refused_after_the_scope() -> TestResult {
    let issue = json!({ "pointer": "/extra", "rule": "unknownKeys" });
    let known = answer("GET", &format!("{CHANNEL}?extra=1"), None).await?;
    let hidden = answer("GET", &format!("{HIDDEN_CHANNEL}?extra=1"), None).await?;

    assert_refused(&known, 400, "api.schema_invalid", Some(issue));
    assert_eq!(known.asked.len(), 1);
    assert_refused(&hidden, 404, "api.not_found", None);

    Ok(())
}

#[tokio::test]
async fn a_scope_hook_that_fails_is_the_500() -> TestResult {
    let answer = answer("GET", UNREADABLE_CHANNEL, None).await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert!(!answer.body.to_string().contains("members"));

    Ok(())
}

#[tokio::test]
async fn the_outermost_scope_is_resolved_first_and_lent_to_the_next() -> TestResult {
    let nested = answer("GET", &format!("{WORKSPACE}{}", &CHANNEL[3..]), None).await?;
    let hidden = answer(
        "GET",
        &format!("{HIDDEN_WORKSPACE}{}", &HIDDEN_CHANNEL[3..]),
        None,
    )
    .await?;

    assert_eq!(nested.status, 200, "{}", nested.body);
    assert_eq!(nested.body["name"], "the channel of the workspace");
    assert_eq!(
        nested.asked,
        [
            "workspace 01",
            "false channel 01 for 01 in Some(\"the workspace\")"
        ]
    );
    assert_refused(&hidden, 404, "api.not_found", None);
    assert_eq!(hidden.asked, ["workspace ff"]);

    Ok(())
}

const CHANNEL_ASKED: &str = "false channel 01 for 01 in None";
const ROLES_ASKED: &str = "roles [Owner, Editor]";
const THROTTLE_ASKED: &str = "throttle write";
const NEW_EFFORT_ASKED: &str = "roles [Owner] to send /effort";
const TITLE_ASKED: &str = "roles [Owner] to send /title";

/// The body of a change the contract takes.
fn change() -> Option<Value> {
    Some(json!({ "title": "Renamed", "expectedVersion": 1 }))
}

fn proof(token: &str) -> Option<Value> {
    Some(json!({ "reauthToken": token }))
}

#[tokio::test]
async fn an_allowed_right_lets_the_request_through() -> TestResult {
    let body = Some(json!({ "userId": ADA }));
    let assigned = answer("POST", &format!("{CHANNEL}{TASK}/assign"), body).await?;
    let updated = answer("PATCH", &format!("{CHANNEL}{TASK}"), change()).await?;
    let amended = answer("PATCH", &format!("{CHANNEL}{TASK}/amend"), change()).await?;

    assert_eq!(assigned.status, 200, "{}", assigned.body);
    assert_eq!(
        assigned.body["title"],
        format!("for {ADA} in the channel").as_str()
    );
    assert_eq!(assigned.asked, [CHANNEL_ASKED, ROLES_ASKED]);

    assert_eq!(updated.status, 200, "{}", updated.body);
    assert_eq!(
        updated.asked,
        [CHANNEL_ASKED, &TASK.replace("/tasks/", "update ")]
    );

    assert_eq!(amended.status, 200, "{}", amended.body);
    assert_eq!(
        amended.asked,
        [CHANNEL_ASKED, &format!("update {ADA}"), TITLE_ASKED]
    );

    Ok(())
}

#[tokio::test]
async fn a_denied_right_is_its_error_before_the_400_of_the_body() -> TestResult {
    let body = || Some(json!({}));
    let issue = json!({ "pointer": "/userId", "rule": "required" });
    let allowed = answer("POST", &format!("{CHANNEL}{TASK}/assign"), body()).await?;
    let read_only = answer("POST", &format!("{READ_ONLY_CHANNEL}{TASK}/assign"), body()).await?;
    let foreign = answer("PATCH", &format!("{CHANNEL}{FOREIGN_TASK}"), body()).await?;
    let hidden = answer("PATCH", &format!("{CHANNEL}{HIDDEN_TASK}"), body()).await?;

    assert_refused(&allowed, 400, "api.schema_invalid", Some(issue));
    assert_eq!(allowed.asked, [CHANNEL_ASKED, ROLES_ASKED]);
    assert_refused(&read_only, 403, "api.forbidden", None);
    assert_refused(&foreign, 403, "api.forbidden", None);
    assert_refused(&hidden, 404, "api.not_found", None);

    Ok(())
}

#[tokio::test]
async fn a_wrong_path_subject_is_refused_before_its_hook() -> TestResult {
    let answer = answer("PATCH", &format!("{CHANNEL}/tasks/first"), Some(json!({}))).await?;
    let issue = json!({ "pointer": "/taskId", "rule": "format" });

    assert_refused(&answer, 400, "api.schema_invalid", Some(issue));
    assert_eq!(answer.asked, [CHANNEL_ASKED]);

    Ok(())
}

#[tokio::test]
async fn a_rule_is_asked_with_the_proof_of_the_body() -> TestResult {
    let path = format!("{CHANNEL}{TASK}/purge");
    let allowed = answer("POST", &path, proof("fresh")).await?;
    let with_extra = Some(json!({ "reauthToken": "expired", "extra": 1 }));
    let denied = answer("POST", &path, with_extra).await?;

    assert_eq!(allowed.status, 204, "{}", allowed.body);
    assert_eq!(allowed.asked, [CHANNEL_ASKED, "recentAuth PurgeTask fresh"]);
    assert_refused(&denied, 401, "api.reauthentication_required", None);
    assert_eq!(
        denied.asked,
        [CHANNEL_ASKED, "recentAuth PurgeTask expired"]
    );

    Ok(())
}

#[tokio::test]
async fn an_absent_or_wrong_proof_is_refused_before_its_hook() -> TestResult {
    for (body, rule) in [
        (json!({}), "required"),
        (json!({ "reauthToken": 7 }), "type"),
        (json!({ "reauthToken": "" }), "minLength"),
    ] {
        let answer = answer("POST", &format!("{CHANNEL}{TASK}/purge"), Some(body)).await?;
        let issue = json!({ "pointer": "/reauthToken", "rule": rule });

        assert_refused(&answer, 400, "api.schema_invalid", Some(issue));
        assert_eq!(answer.asked, [CHANNEL_ASKED], "{rule}");
    }

    Ok(())
}

#[tokio::test]
async fn requirements_are_asked_in_their_order_until_the_first_denial() -> TestResult {
    let read_only = format!("{READ_ONLY_CHANNEL}{TASK}/wipe");
    let allowed = answer("POST", &format!("{CHANNEL}{TASK}/wipe"), proof("fresh")).await?;
    let first_denied = answer("POST", &read_only, proof("expired")).await?;
    let second_denied = answer("POST", &read_only, proof("fresh")).await?;
    let fresh_asked = "recentAuth PurgeTask fresh";

    assert_eq!(allowed.status, 204, "{}", allowed.body);
    assert_eq!(allowed.asked, [CHANNEL_ASKED, fresh_asked, ROLES_ASKED]);
    assert_refused(&first_denied, 401, "api.reauthentication_required", None);
    assert_eq!(first_denied.asked[1..], ["recentAuth PurgeTask expired"]);
    assert_refused(&second_denied, 403, "api.forbidden", None);
    assert_eq!(second_denied.asked[1..], [fresh_asked, ROLES_ASKED]);

    Ok(())
}

#[tokio::test]
async fn a_requirement_hook_that_fails_is_the_500() -> TestResult {
    let body = Some(json!({ "userId": ADA }));
    let answer = answer("POST", &format!("{ROLELESS_CHANNEL}{TASK}/assign"), body).await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert!(!answer.body.to_string().contains("roles"));

    Ok(())
}

#[tokio::test]
async fn the_handler_is_given_the_version_without_its_quotes() -> TestResult {
    let path = format!("{CHANNEL}{TASK}/revise");

    for tag in ["\"7\"", "W/\"7\""] {
        let answer = answer_with("PATCH", &path, &[("if-match", tag)], change()).await?;

        assert_eq!(answer.status, 200, "{tag}: {}", answer.body);
        assert_eq!(answer.body["title"], "over 7", "{tag}");
    }

    Ok(())
}

/// The headers the boundary derives, as the Node servers send them.
fn derived_headers(answer: &Answer) -> [Option<&str>; 4] {
    ["etag", "deprecation", "sunset", "link"].map(|name| answer.header(name))
}

#[tokio::test]
async fn a_versioned_and_deprecated_success_carries_its_derived_headers_when_replayed_too() -> TestResult
{
    let served = Served::start()?;
    let bearer = bearer(ADA);
    let path = format!("{CHANNEL}/tasks/{ADA}/revise");
    let sent = [
        ("authorization", bearer.as_str()),
        KEY,
        ("if-match", "\"7\""),
    ];
    let link = format!("<{CHANNEL}/tasks/{ADA}>; rel=\"successor-version\"");

    for _ in 0..2 {
        let answer = served.send("PATCH", &path, &sent, change()).await?;

        assert_eq!(answer.status, 200, "{}", answer.body);
        assert_eq!(
            derived_headers(&answer),
            [
                Some("\"7\""),
                Some("@1798675200"),
                Some("Wed, 30 Jun 2027 00:00:00 GMT"),
                Some(link.as_str()),
            ]
        );
    }

    assert_eq!(served.handled(), ["over 7"]);

    Ok(())
}

#[tokio::test]
async fn a_version_that_is_no_entity_tag_is_the_500_without_derived_headers() -> TestResult {
    let path = format!("{CHANNEL}/tasks/{ADA}/revise");
    let past_safe_integers = &[("if-match", "\"9007199254740992\"")];
    let answer = answer_with("PATCH", &path, past_safe_integers, change()).await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert_eq!(derived_headers(&answer), [None; 4]);

    Ok(())
}

#[tokio::test]
async fn a_versioned_read_answers_each_caller_their_own_body_and_never_a_304() -> TestResult {
    let served = Served::start()?;
    let path = format!("{CHANNEL}{TASK}");
    let without_effort = task_without_effort(TASK, "read");
    let mut with_effort = without_effort.clone();

    with_effort["effort"] = json!(EFFORT);

    for (user_id, expected) in [(ADA, &with_effort), (EFFORTLESS, &without_effort)] {
        let bearer = bearer(user_id);

        // The version is the same for both callers, so a reply to one of them says nothing of what the other may read.
        for known in ["\"0\"", "\"2\"", "W/\"2\"", "*"] {
            let sent = [("authorization", bearer.as_str()), ("if-none-match", known)];
            let answer = served.send("GET", &path, &sent, None).await?;

            assert_eq!(answer.status, 200, "{user_id} {known}");
            assert_eq!(&answer.body, expected, "{user_id} {known}");
            assert_eq!(answer.header("etag"), Some("\"2\""));
            assert_eq!(answer.header("cache-control"), Some("private, max-age=60"));
            assert_eq!(answer.header("vary"), Some("Authorization, Cookie"));
        }
    }

    Ok(())
}

#[tokio::test]
async fn an_error_of_a_deprecated_operation_carries_no_derived_header() -> TestResult {
    let path = format!("{CHANNEL}/tasks/{ADA}/revise");
    let answer = answer("PATCH", &path, change()).await?;

    assert_refused(&answer, 428, "api.precondition_required", None);
    assert_eq!(derived_headers(&answer), [None; 4]);

    Ok(())
}

#[tokio::test]
async fn an_absent_or_unreadable_version_is_refused_before_the_400_of_the_body() -> TestResult {
    let path = format!("{CHANNEL}{TASK}/revise");
    let required = (428, "api.precondition_required");
    let failed = (412, "api.precondition_failed");

    for (headers, (status, code)) in [
        (&[][..], required),
        (&[("if-match", "")], required),
        (&[("if-match", "*")], required),
        (&[("if-match", "7")], failed),
        (&[("if-match", "\"7\", \"8\"")], failed),
    ] {
        let answer = answer_with("PATCH", &path, headers, Some(json!({}))).await?;

        assert_refused(&answer, status, code, None);
    }

    let sent = &[("if-match", "\"7\"")];
    let wrong_body = answer_with("PATCH", &path, sent, Some(json!({}))).await?;
    let issue = json!({ "pointer": "/expectedVersion", "rule": "required" });

    assert_refused(&wrong_body, 400, "api.schema_invalid", Some(issue));

    Ok(())
}

#[tokio::test]
async fn a_denied_right_is_refused_before_an_absent_version() -> TestResult {
    let path = format!("{CHANNEL}{FOREIGN_TASK}/revise");
    let answer = answer("PATCH", &path, change()).await?;

    assert_refused(&answer, 403, "api.forbidden", None);

    Ok(())
}

/// Asserts the 403 of a caller who may not send the member at `pointer`.
fn assert_member_refused(answer: &Answer, pointer: &str) {
    assert_refused(answer, 403, "api.forbidden", None);
    assert_eq!(answer.body["pointer"], pointer, "{}", answer.body);
}

#[tokio::test]
async fn the_right_of_a_restricted_member_is_asked_when_it_is_sent() -> TestResult {
    let with_effort = || Some(json!({ "title": "Estimated", "effort": 3 }));
    let without_effort = Some(json!({ "title": "Estimated" }));
    let owner = answer("POST", &format!("{CHANNEL}/tasks"), with_effort()).await?;
    let editor = answer("POST", &format!("{EDITED_CHANNEL}/tasks"), with_effort()).await?;
    let not_sent = answer("POST", &format!("{EDITED_CHANNEL}/tasks"), without_effort).await?;

    assert_eq!(owner.status, 201, "{}", owner.body);
    assert_eq!(owner.asked[1..], [THROTTLE_ASKED, ROLES_ASKED, NEW_EFFORT_ASKED]);
    assert_member_refused(&editor, "/effort");
    assert_eq!(editor.asked[1..], [THROTTLE_ASKED, ROLES_ASKED, NEW_EFFORT_ASKED]);
    assert_eq!(not_sent.status, 201, "{}", not_sent.body);
    assert_eq!(not_sent.asked[1..], [THROTTLE_ASKED, ROLES_ASKED]);

    Ok(())
}

#[tokio::test]
async fn the_right_of_a_restricted_member_is_asked_once_when_an_item_of_a_list_body_sends_it()
-> TestResult {
    let with_effort = || {
        Some(json!([
            { "title": "Plain" },
            { "title": "First", "effort": 3 },
            { "title": "Second", "effort": 5 }
        ]))
    };
    let without_effort = Some(json!([{ "title": "Plain" }]));
    let owner = answer("POST", &format!("{CHANNEL}/tasks/import"), with_effort()).await?;
    let path = format!("{EDITED_CHANNEL}/tasks/import");
    let editor = answer("POST", &path, with_effort()).await?;
    let not_sent = answer("POST", &path, without_effort).await?;

    assert_eq!(owner.status, 201, "{}", owner.body);
    assert_eq!(owner.asked[1..], [THROTTLE_ASKED, ROLES_ASKED, NEW_EFFORT_ASKED]);
    assert_member_refused(&editor, "/effort");
    assert_eq!(not_sent.status, 201, "{}", not_sent.body);
    assert_eq!(not_sent.asked[1..], [THROTTLE_ASKED, ROLES_ASKED]);

    Ok(())
}

#[tokio::test]
async fn a_restricted_member_is_refused_between_the_400_of_the_body_and_the_rules() -> TestResult {
    let path = format!("{EDITED_CHANNEL}/tasks");
    let wrong_body = answer("POST", &path, Some(json!({ "effort": 3 }))).await?;
    let frozen = answer(
        "POST",
        &path,
        Some(json!({ "title": "frozen", "effort": 3 })),
    )
    .await?;
    let only_frozen = answer("POST", &path, Some(json!({ "title": "frozen" }))).await?;
    let issue = json!({ "pointer": "/title", "rule": "required" });

    assert_refused(&wrong_body, 400, "api.schema_invalid", Some(issue));
    assert_eq!(wrong_body.asked[1..], [THROTTLE_ASKED, ROLES_ASKED]);
    assert_member_refused(&frozen, "/effort");
    assert_eq!(only_frozen.status, 400, "{}", only_frozen.body);

    Ok(())
}

#[tokio::test]
async fn the_rights_of_restricted_members_are_asked_in_their_order_until_the_first_denial()
-> TestResult {
    let body = || Some(json!({ "title": "Renamed", "effort": 3, "expectedVersion": 1 }));
    let amend = |channel: &str, task: &str| format!("{channel}{task}/amend");
    let allowed = answer("PATCH", &amend(CHANNEL, TASK), body()).await?;
    let no_effort = answer("PATCH", &amend(EDITED_CHANNEL, PLANNED_TASK), body()).await?;
    let no_title = answer("PATCH", &amend(EDITED_CHANNEL, TASK), body()).await?;

    assert_eq!(allowed.status, 200, "{}", allowed.body);
    assert_eq!(
        allowed.asked[2..],
        ["effort 02 to send /effort", TITLE_ASKED]
    );
    assert_member_refused(&no_effort, "/effort");
    assert_eq!(no_effort.asked[2..], ["effort cc to send /effort"]);
    assert_member_refused(&no_title, "/title");

    Ok(())
}

#[tokio::test]
async fn a_hook_of_a_restricted_member_that_fails_is_the_500() -> TestResult {
    let body = Some(json!({ "effort": 3, "expectedVersion": 1 }));
    let answer = answer("PATCH", &format!("{CHANNEL}{EFFORTLESS_TASK}"), body).await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert!(!answer.body.to_string().contains("effort"));

    Ok(())
}

/// The answer of `served` to `ADA`, who changes `task` to one of that title.
async fn change_title(
    served: &Served,
    task: &str,
    title: &str,
) -> Result<Answer, Box<dyn Error>> {
    let bearer = bearer(ADA);
    let headers = [("authorization", bearer.as_str()), KEY];
    let body = Some(json!({ "title": title, "expectedVersion": 1 }));

    served
        .send("PATCH", &format!("{CHANNEL}{task}"), &headers, body)
        .await
}

/// The JSON of the task at `path` the handlers answer, without its effort.
fn task_without_effort(path: &str, title: &str) -> Value {
    json!({
        "taskId": path.replace("/tasks/", ""),
        "title": title,
        "state": "open",
        "version": 2,
        "createdAt": "2026-01-01T00:00:00Z"
    })
}

#[tokio::test]
async fn a_member_of_a_reply_goes_out_when_its_right_allows_it() -> TestResult {
    let served = Served::start()?;
    let updated = change_title(&served, TASK, WEIGHED).await?;
    let (counted, _) = tally(ADA, TASK).await?;

    for (answer, title) in [(updated, "updated"), (counted, "counted")] {
        let mut expected = task_without_effort(TASK, title);

        expected["effort"] = json!(EFFORT);

        assert_eq!(answer.status, 200, "{}", answer.body);
        assert_eq!(answer.body, expected);
        assert_eq!(answer.asked[2..], ["effort 02 to see /effort"]);
    }

    Ok(())
}

#[tokio::test]
async fn a_member_of_a_reply_is_absent_when_its_right_is_denied() -> TestResult {
    let served = Served::start()?;
    let updated = change_title(&served, PLANNED_TASK, WEIGHED).await?;
    let (counted, _) = tally(ADA, PLANNED_TASK).await?;

    for (answer, title) in [(&updated, "updated"), (&counted, "counted")] {
        assert_eq!(answer.status, 200, "{}", answer.body);
        assert_eq!(answer.body, task_without_effort(PLANNED_TASK, title));
        assert_eq!(answer.asked[2..], ["effort cc to see /effort"]);
    }

    let replay = change_title(&served, PLANNED_TASK, WEIGHED).await?;

    assert_eq!(replay.header(REPLAYED), Some("true"));
    assert_eq!(replay.text, updated.text);
    assert_eq!(served.handled(), ["updated"]);

    // The stored reply goes out as it is: what comes before the key is asked again, the right of its member is not.
    assert_eq!(replay.asked[3..], updated.asked[..2]);

    Ok(())
}

/// The ids of `tasks`, paths of a task.
fn ids_of(tasks: &[&str]) -> Vec<String> {
    tasks
        .iter()
        .map(|task| task.replace("/tasks/", ""))
        .collect()
}

/// The answer of the operation `name` of the tasks of `CHANNEL` to `ADA`, who sends the ids of `tasks`.
async fn listed(name: &str, tasks: &[&str]) -> Result<Answer, Box<dyn Error>> {
    let body = Some(json!({ "ids": ids_of(tasks) }));

    answer("POST", &format!("{CHANNEL}/tasks/{name}"), body).await
}

/// The JSON of the task at `path` in a list, with its effort only when the caller may see it.
fn listed_task(path: &str) -> Value {
    let mut task = task_without_effort(path, "listed");

    if path != PLANNED_TASK {
        task["effort"] = json!(EFFORT);
    }

    task
}

#[tokio::test]
async fn the_right_of_a_member_is_asked_of_the_id_of_each_item_of_a_reply() -> TestResult {
    let tasks = [TASK, PLANNED_TASK, FOREIGN_TASK];
    let [first, planned, foreign] = tasks.map(listed_task);
    let text = ids_of(&tasks).join(" ");
    let list = listed("review", &tasks).await?;
    let nested = answer(
        "POST",
        &format!("{CHANNEL}/tasks/search"),
        Some(json!({ "text": text })),
    )
    .await?;

    for (answer, expected, pointer) in [
        (list, json!([first, planned, foreign]), "/effort"),
        (
            nested,
            json!({ "items": [first, planned, foreign] }),
            "/items/*/effort",
        ),
    ] {
        assert_eq!(answer.status, 200, "{}", answer.body);
        assert_eq!(answer.body, expected);
        assert_eq!(
            answer.asked[1..],
            ["02", "cc", "aa"].map(|task| format!("effort {task} to see {pointer}"))
        );
    }

    Ok(())
}

#[tokio::test]
async fn the_right_of_a_member_is_asked_of_the_id_of_each_value_of_a_table() -> TestResult {
    let table = listed("batch", &[TASK, PLANNED_TASK]).await?;
    let expected: BTreeMap<String, Value> = [TASK, PLANNED_TASK]
        .map(|task| (task.replace("/tasks/", ""), listed_task(task)))
        .into();

    assert_eq!(table.status, 200, "{}", table.body);
    assert_eq!(table.body, json!(expected));
    assert_eq!(
        table.asked[1..],
        ["effort 02 to see /effort", "effort cc to see /effort"]
    );

    Ok(())
}

#[tokio::test]
async fn the_right_of_a_member_of_a_reply_is_asked_with_its_parameters() -> TestResult {
    let body = || Some(json!({ "ids": ids_of(&[TASK]) }));
    let allowed = answer("POST", &format!("{EDITED_CHANNEL}/tasks/grade"), body()).await?;
    let denied = answer("POST", &format!("{READ_ONLY_CHANNEL}/tasks/grade"), body()).await?;

    for (answer, task) in [
        (allowed, listed_task(TASK)),
        (denied, task_without_effort(TASK, "listed")),
    ] {
        assert_eq!(answer.status, 200, "{}", answer.body);
        assert_eq!(answer.body, json!([task]));
        assert_eq!(answer.asked[1..], ["roles [Editor] to see /effort"]);
    }

    Ok(())
}

#[tokio::test]
async fn one_item_whose_hook_fails_is_the_500_of_the_whole_list() -> TestResult {
    let answer = listed("review", &[TASK, EFFORTLESS_TASK, PLANNED_TASK]).await?;

    assert_refused(&answer, 500, "api.internal", None);

    for kept_in in ["effort", &EFFORT.to_string(), "listed"] {
        assert!(!answer.text.contains(kept_in), "{}", answer.text);
    }

    Ok(())
}

#[tokio::test]
async fn a_member_beside_no_id_is_absent_and_its_right_is_not_asked() -> TestResult {
    let answer = listed("gather", &[TASK, PLANNED_TASK]).await?;
    let [first, planned] = [TASK, PLANNED_TASK].map(|task| task.replace("/tasks/", ""));

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(
        answer.body,
        json!([
            { "estimates": [{ "taskId": first, "effort": EFFORT }, {}] },
            { "estimates": [{ "taskId": planned }, {}] }
        ])
    );
    assert_eq!(
        answer.asked[1..],
        ["02", "cc"].map(|task| format!("estimate {task} to see /estimates/*/effort"))
    );

    Ok(())
}

#[tokio::test]
async fn a_member_whose_id_another_right_hides_is_absent_and_its_right_is_not_asked() -> TestResult
{
    let answer = listed("reveal", &[TASK, PLANNED_TASK]).await?;
    let mut hidden = task_without_effort(PLANNED_TASK, "listed");

    hidden.as_object_mut().ok_or("no object")?.remove("taskId");

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body, json!([listed_task(TASK), hidden]));
    assert_eq!(
        answer.asked[1..],
        [
            "effort 02 to see /taskId",
            "effort cc to see /taskId",
            "effort 02 to see /effort"
        ]
    );

    Ok(())
}

#[tokio::test]
async fn the_right_of_a_member_the_reply_has_not_is_not_asked() -> TestResult {
    let served = Served::start()?;
    let answer = change_title(&served, EFFORTLESS_TASK, "Renamed").await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body, task_without_effort(EFFORTLESS_TASK, "updated"));
    assert_eq!(answer.asked.len(), 2, "{:?}", answer.asked);

    Ok(())
}

#[tokio::test]
async fn a_hook_of_a_member_of_a_reply_that_fails_is_the_500_and_releases_the_key() -> TestResult {
    let served = Served::start()?;
    let updated = change_title(&served, EFFORTLESS_TASK, WEIGHED).await?;
    let (counted, _) = tally(ADA, EFFORTLESS_TASK).await?;

    for (answer, title) in [(&updated, "updated"), (&counted, "counted")] {
        assert_refused(answer, 500, "api.internal", None);

        for kept_in in ["effort", &EFFORT.to_string(), title] {
            assert!(!answer.text.contains(kept_in), "{}", answer.text);
        }

        assert_eq!(
            answer.asked[2..],
            ["effort bb to see /effort", "failed: the efforts are gone"]
        );
    }

    let retry = change_title(&served, EFFORTLESS_TASK, "Renamed").await?;

    assert_eq!(retry.status, 200, "{}", retry.body);
    assert_eq!(retry.header(REPLAYED), None);
    assert_eq!(
        served.store_calls(),
        ["begin", "abandon", "begin", "complete"]
    );

    Ok(())
}

/// The keys the Node server's `authorizeRequest` gave its decide hook for the same api, buckets, sources and values:
/// `write` for `ADA` and for a guest, `tally` for `ADA` and for `GRACE`, on `CHANNEL` and `TASK`, and `pages` for the
/// page 7 of `TASK`, which it counts as a number.
const NODE_WRITE_KEY_OF_ADA: &str =
    "aed64bbf90872b4ff10a3b72fc989a8b403ff5b07dd90a2371446c1b0d5ea4f4";
const NODE_WRITE_KEY_OF_A_GUEST: &str =
    "de08692c567cc9158ec86676a1dec95606132002ac00cb6310980fff74840dd5";
const NODE_TALLY_KEY_OF_ADA: &str =
    "c772c45a4416d7fa806a8b1a6476f5403c3187aa075ced4d178c44abd553e403";
const NODE_TALLY_KEY_OF_GRACE: &str =
    "cb2d9efd3265b13ccd96c0c4fe6b4e8243a596145aa5569dc2e69598a875be9b";
const NODE_PAGES_KEY: &str = "8613f6237ff18dd993d6aefbaf5efc2d2fc093c665bab97893279e6c2f36a41a";

fn bucket(id: &'static str, key: &str, limits: Option<(u64, u64)>) -> ThrottleBucket {
    ThrottleBucket {
        id,
        key: key.to_owned(),
        limit: limits.map(|(limit, _)| limit),
        window: limits.map(|(_, window_ms)| Duration::from_millis(window_ms)),
    }
}

/// The answer to `user_id`, who tallies `task` of `CHANNEL`, and the bucket the hook got.
async fn tally(
    user_id: &str,
    task: &str,
) -> Result<(Answer, Vec<ThrottleBucket>), Box<dyn Error>> {
    let served = Served::start()?;
    let bearer = bearer(user_id);
    let headers = [("authorization", bearer.as_str()), KEY];
    let body = Some(json!({ "userId": ADA }));
    let answer = served
        .send("POST", &format!("{CHANNEL}{task}/tally"), &headers, body)
        .await?;

    Ok((answer, copy_of(&served.shared.buckets)))
}

#[tokio::test]
async fn a_throttle_is_asked_with_the_bucket_of_the_caller() -> TestResult {
    let served = Served::start()?;
    let answer = served.create("Counted").await?;

    assert_eq!(answer.status, 201, "{}", answer.body);
    assert_eq!(
        answer.asked,
        [CHANNEL_ASKED, THROTTLE_ASKED, ROLES_ASKED]
    );
    assert_eq!(
        copy_of(&served.shared.buckets),
        [bucket("write", NODE_WRITE_KEY_OF_ADA, Some((60, 60_000)))]
    );

    Ok(())
}

#[tokio::test]
async fn a_full_bucket_is_the_429_with_its_delay_and_the_next_requirement_is_not_asked()
-> TestResult {
    let served = Served::start()?;
    let bearer = bearer(THROTTLED);
    let headers = [("authorization", bearer.as_str()), KEY];
    let body = Some(json!({ "title": "Too many" }));
    let answer = served
        .send("POST", &format!("{CHANNEL}/tasks"), &headers, body)
        .await?;

    assert_refused(&answer, 429, "api.rate_limited", None);
    assert_eq!(answer.header("retry-after"), Some("2"));
    assert_eq!(answer.asked[1..], [THROTTLE_ASKED]);
    assert_eq!(served.handled(), [""; 0]);

    Ok(())
}

#[tokio::test]
async fn a_throttle_hook_that_fails_is_the_500() -> TestResult {
    let (answer, _) = tally(UNCOUNTED, TASK).await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert!(!answer.text.contains("counters"), "{}", answer.text);

    Ok(())
}

#[tokio::test]
async fn a_bucket_counts_the_path_the_scope_and_the_members_of_the_caller() -> TestResult {
    let encoded = TASK.replacen("/2", "/%32", 1);
    let (answer, of_ada) = tally(ADA, &encoded).await?;
    let (_, of_grace) = tally(GRACE, TASK).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(of_ada, [bucket("tally", NODE_TALLY_KEY_OF_ADA, None)]);
    assert_eq!(of_grace, [bucket("tally", NODE_TALLY_KEY_OF_GRACE, None)]);

    Ok(())
}

#[tokio::test]
async fn a_bucket_counts_a_number_of_the_path_as_a_number() -> TestResult {
    let (answer, buckets) = tally(ADA, &format!("{TASK}/pages/7")).await?;

    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(answer.body["title"], "counted on page 7");
    assert_eq!(buckets, [bucket("pages", NODE_PAGES_KEY, None)]);

    Ok(())
}

#[tokio::test]
async fn a_wrong_path_value_is_refused_before_its_bucket_is_asked() -> TestResult {
    for (path, pointer) in [
        ("/tasks/none".to_owned(), "/taskId"),
        (format!("{TASK}/pages/seven"), "/page"),
    ] {
        let (answer, buckets) = tally(ADA, &path).await?;

        assert_eq!(answer.status, 400, "{}", answer.body);
        assert_eq!(answer.body["issues"][0]["pointer"], pointer);
        assert_eq!(buckets, [], "{path}");
    }

    Ok(())
}

#[tokio::test]
async fn a_guest_counts_as_null() -> TestResult {
    let served = Served::start()?;
    let bearer = bearer(ADA);
    let body = || Some(json!({ "title": "More tea" }));
    let as_ada = [("authorization", bearer.as_str()), KEY];

    for headers in [&[KEY][..], &as_ada] {
        let answer = served
            .send("POST", "/v1/suggestions", headers, body())
            .await?;

        assert_eq!(answer.status, 201, "{}", answer.body);
    }

    let limits = Some((60, 60_000));

    assert_eq!(
        copy_of(&served.shared.buckets),
        [
            bucket("write", NODE_WRITE_KEY_OF_A_GUEST, limits),
            bucket("write", NODE_WRITE_KEY_OF_ADA, limits)
        ]
    );

    Ok(())
}

const REPLAYED: &str = "idempotency-replayed";
/// The keys the Node server gives `KEY` on `createTask` for `ADA`, and on `announce`, whose callers it does not know.
const NODE_KEY_OF_ADA: &str = "10d0215d5e2be96382f893053f47d4a071971a9972617060c85dc92ff584c6b7";
const NODE_KEY_OF_ANYONE: &str = "8a7a65d23fb6e6b9635d226eee96bcda8f73fcb91c521bfe90cddc6241690b28";

/// Asserts that the request before gave its key up, so that a corrected one runs. The handlers were given `handled`.
async fn assert_runs_again(served: &Served, handled: &[&str]) -> TestResult {
    let retry = served.create("Corrected").await?;

    assert_eq!(retry.status, 201, "{}", retry.body);
    assert_eq!(retry.body["title"], "Corrected");
    assert_eq!(retry.header(REPLAYED), None);
    assert_eq!(served.handled(), handled);
    assert_eq!(
        served.store_calls(),
        ["begin", "abandon", "begin", "complete"]
    );

    Ok(())
}

#[tokio::test]
async fn a_write_without_its_key_is_refused_before_the_store() -> TestResult {
    let served = Served::start()?;
    let bearer = bearer(ADA);
    let headers = [("authorization", bearer.as_str())];
    let body = Some(json!({ "title": "No key" }));
    let answer = served
        .send("POST", &format!("{CHANNEL}/tasks"), &headers, body)
        .await?;
    let issue = json!({ "pointer": "/idempotency-key", "rule": "required" });

    assert_refused(&answer, 400, "api.schema_invalid", Some(issue));
    assert_eq!(served.store_calls(), [""; 0]);

    Ok(())
}

#[tokio::test]
async fn a_retry_gets_the_first_reply_and_the_replay_flag() -> TestResult {
    let served = Served::start()?;
    let first = served.create("Only once").await?;
    let replay = served.create("Only once").await?;

    assert_eq!(first.status, 201, "{}", first.body);
    assert_eq!(first.header(REPLAYED), None);
    assert_eq!(replay.status, 201, "{}", replay.body);
    assert_eq!(replay.header(REPLAYED), Some("true"));
    assert_eq!(replay.text, first.text);
    assert_eq!(served.handled(), ["Only once"]);

    Ok(())
}

#[tokio::test]
async fn a_key_reused_with_another_body_is_the_422() -> TestResult {
    let served = Served::start()?;
    let first = served.create("First body").await?;
    let other = served.create("Other body").await?;

    assert_eq!(first.status, 201, "{}", first.body);
    assert_refused(&other, 422, "api.idempotency_key_reused", None);
    assert_eq!(served.handled(), ["First body"]);

    Ok(())
}

#[tokio::test]
async fn a_key_still_running_is_the_409_and_the_first_request_completes() -> TestResult {
    let served = Served::start()?;
    let second = async {
        served.shared.waits.notified().await;

        let answer = served.create("waits").await;

        served.shared.goes_on.notify_one();

        answer
    };
    let (first, second) = tokio::join!(served.create("waits"), second);
    let (first, second) = (first?, second?);

    assert_refused(&second, 409, "api.idempotency_in_progress", None);
    assert_eq!(
        second.header("content-type"),
        Some("application/problem+json")
    );
    assert_eq!(first.status, 201, "{}", first.body);
    assert_eq!(first.body["title"], "waits");
    assert_eq!(first.header(REPLAYED), None);
    assert_eq!(served.handled(), ["waits"]);

    Ok(())
}

#[tokio::test]
async fn a_declared_error_of_the_handler_is_replayed_byte_for_byte() -> TestResult {
    let served = Served::start()?;
    let first = served.create("missing").await?;
    let replay = served.create("missing").await?;

    assert_refused(&first, 404, "api.not_found", None);
    assert_eq!(replay.status, 404);
    assert_eq!(replay.text, first.text);
    assert_eq!(replay.headers, first.headers);
    assert_eq!(served.handled(), ["missing"]);

    Ok(())
}

#[tokio::test]
async fn a_member_refused_with_a_403_claims_no_key() -> TestResult {
    let served = Served::start()?;
    let body = json!({ "title": "Estimated", "effort": 3 });
    let answer = served.create_in(EDITED_CHANNEL, body).await?;

    assert_member_refused(&answer, "/effort");
    assert_eq!(served.store_calls(), [""; 0]);

    Ok(())
}

#[tokio::test]
async fn an_input_rule_that_refuses_or_fails_releases_the_key() -> TestResult {
    let refused = Served::start()?;
    let answer = refused.create("frozen").await?;
    let issue = json!({ "pointer": "/title", "rule": "app.frozen" });

    assert_refused(&answer, 400, "api.schema_invalid", Some(issue));
    assert_runs_again(&refused, &["Corrected"]).await?;

    let failed = Served::start()?;
    let answer = failed.create("unruled").await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert_eq!(
        answer.asked.last().map(String::as_str),
        Some("failed: the rules are gone")
    );

    assert_runs_again(&failed, &["Corrected"]).await
}

#[tokio::test]
async fn a_handler_that_fails_releases_the_key() -> TestResult {
    for (title, heard) in [
        ("broken", Some("failed: the tasks are gone")),
        ("panics", Some("failed: the app's code panicked: no task")),
        ("declared 500", None),
    ] {
        let served = Served::start()?;
        let answer = served.create(title).await?;
        let failure = answer
            .asked
            .iter()
            .find(|question| question.starts_with("failed"));

        assert_refused(&answer, 500, "api.internal", None);
        assert_eq!(failure.map(String::as_str), heard, "{title}");
        assert_runs_again(&served, &[title, "Corrected"]).await?;
    }

    Ok(())
}

#[tokio::test]
async fn the_keys_are_those_of_the_node_server() -> TestResult {
    let served = Served::start()?;
    let body = Some(json!({ "title": "Open day" }));

    served.create("Plan").await?;
    served
        .send("POST", "/v1/announcements", &[KEY], body)
        .await?;

    assert_eq!(served.claimed_keys(), [NODE_KEY_OF_ADA, NODE_KEY_OF_ANYONE]);

    Ok(())
}

#[tokio::test]
async fn a_guest_and_a_caller_have_keys_of_their_own() -> TestResult {
    let served = Served::start()?;
    let bearer = bearer(ADA);
    let as_ada = [("authorization", bearer.as_str()), KEY];

    for (headers, replayed) in [
        (&as_ada[..], None),
        (&[KEY][..], None),
        (&as_ada[..], Some("true")),
        (&[KEY][..], Some("true")),
    ] {
        let body = Some(json!({ "title": "More tea" }));
        let answer = served
            .send("POST", "/v1/suggestions", headers, body)
            .await?;

        assert_eq!(answer.status, 201, "{}", answer.body);
        assert_eq!(answer.header(REPLAYED), replayed, "{headers:?}");
    }

    assert_eq!(
        served.handled(),
        [format!("of {:?}", Some(ADA)), "of None".to_owned()]
    );

    Ok(())
}
