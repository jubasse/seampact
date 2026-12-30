//! Compiled by `router_module.rs` beside the generated modules: an app whose hooks resolve scopes.

use std::error::Error;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use seampact_axum::Options;
use seampact_runtime::{Authentication, ScopeResolution};
use serde_json::{Value, json};
use served_api::guarded::handlers::*;
use served_api::guarded::hooks::*;
use served_api::guarded::operations::*;
use served_api::guarded::router::router;
use served_api::guarded::rules::TasksInputRules;
use served_api::guarded::schemas::{Channel, UserPrincipal};
use tower::ServiceExt;

const CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-000000000001";
const HIDDEN_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000ff";
/// The hook cannot tell what it is.
const UNREADABLE_CHANNEL: &str = "/v1/channels/10000000-0000-4000-8000-0000000000ee";
const WORKSPACE: &str = "/v1/workspaces/30000000-0000-4000-8000-000000000001";
const HIDDEN_WORKSPACE: &str = "/v1/workspaces/30000000-0000-4000-8000-0000000000ff";
const ADA: &str = "00000000-0000-4000-8000-000000000001";

type TestResult = Result<(), Box<dyn Error>>;

struct App;

/// The app's value of a channel, which borrows nothing and is no `Clone`.
struct Membership {
    channel_name: String,
}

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

/// Takes the token as the user's id, and tells what it was asked.
#[derive(Default)]
struct Hooks {
    asked: Arc<Mutex<Vec<String>>>,
}

impl Hooks {
    fn hear(&self, question: String) {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(question);
        }
    }
}

/// The end of an id, which tells what the app holds of it.
fn ending(id: &str) -> &str {
    id.get(id.len() - 2..).unwrap_or_default()
}

impl TasksHooks for Hooks {
    type ChannelScope = Membership;
    type WorkspaceScope = Workspace;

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
            _ => ScopeResolution::Resolved(Membership {
                channel_name: "the channel".to_owned(),
            }),
        }
    }
}

struct Rules;

impl TasksInputRules for Rules {}

struct Answer {
    status: u16,
    body: Value,
    /// What the hooks that follow the authentication were asked.
    asked: Vec<String>,
}

/// The answer to one request of `ADA`, through an app of its own.
async fn answer(method: &str, path: &str, body: Option<Value>) -> Result<Answer, Box<dyn Error>> {
    let hooks = Hooks::default();
    let asked = Arc::clone(&hooks.asked);
    let app: Router = router(App, hooks, Rules, Options::new())?;
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {ADA}"));

    if body.is_some() {
        request = request.header("content-type", "application/json");
    }

    let body = body.map(|body| body.to_string()).unwrap_or_default();
    let response = app.oneshot(request.body(Body::from(body))?).await?;
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await?;
    let asked = asked.lock().map_err(|error| error.to_string())?.clone();

    Ok(Answer {
        status,
        body: serde_json::from_slice(&bytes)?,
        asked,
    })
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
