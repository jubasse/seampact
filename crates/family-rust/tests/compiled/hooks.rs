//! Compiled by `schemas_module.rs` beside the generated module: the access hooks of an app, what the boundary makes
//! of their answers, and the context a handler receives. A denial is answered as the same code of a handler is
//! (`outcomes.rs`).

use std::error::Error;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use framework_view::HookRequest;
use generated_schemas::access::hooks::{
    AuthenticateStripe, AuthenticateUser, DecideRightPreferencesDigest, DecideRightRoles,
    DecideRightTasksRead, DecideRightTasksSeeEffort, DecideRightTasksUpdate, DecideRightVisits,
    DecideRuleRecentAuth, DecideRuleThrottle, ResolveChannel, RightPreferencesDigestDenial,
    RightRolesDenial, RightTasksReadDenial, RightTasksSeeEffortDenial, RightTasksUpdateDenial,
    RightVisitsDenial, RuleRecentAuthDenial, RuleThrottleDenial, ScopeChannelDenial, StripeDenial,
    TasksHooks, UserDenial,
};
use generated_schemas::access::operations::{
    CreateTaskContext, DeleteDraftContext, HealthContext,
};
use generated_schemas::access::schemas::{
    ApiForbiddenParams, ApiRateLimitedParams, ReauthIntent, RecentAuthParams, Role, RolesParams,
    UserPrincipal, WebhookCaller,
};
use seampact_runtime::{
    AbsentMember, ApiContract, Authentication, CredentialLocation, CredentialSource, Decision,
    ErrorContract, ErrorFormat, Failure, Headers, IdentityContract, MemberName, ObjectTemplate,
    OperationContract, Purpose, ScopeResolution, SlotPath, Template, TemplateMember,
    ThrottleBucket,
};

const fn member(name: &'static str, slot: &'static str) -> TemplateMember {
    TemplateMember::new(
        MemberName::Fixed(name),
        Template::Slot(SlotPath::new(slot, &[])),
    )
}

const FORMAT: ErrorFormat = ErrorFormat::new(
    "application/problem+json",
    Template::Object(ObjectTemplate::new(&[member("code", "code")]).merging("params")),
    AbsentMember::Omitted,
);
const API_INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
const API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &API_INTERNAL);
const OPERATION: OperationContract = OperationContract::new(&API, "createTask", &FORMAT, &[]);
const USER: IdentityContract = IdentityContract::new(
    "user",
    "UserPrincipal",
    &[CredentialSource::new("bearer", CredentialLocation::Bearer)],
);
const VIEW: HookRequest<'static> = HookRequest {
    path: "/v1/channels/general/tasks",
};
const REQUESTS_PER_WINDOW: u64 = 60;

type TestResult = Result<(), Box<dyn Error>>;

/// The app's own value of a scope.
#[derive(Clone)]
struct Channel {
    owner: String,
}

struct AppHooks;

impl TasksHooks for AppHooks {
    type ChannelScope = Channel;

    async fn authenticate_user(
        &self,
        request: AuthenticateUser<'_>,
    ) -> Authentication<UserPrincipal, UserDenial> {
        match request.credentials.get("bearer") {
            Some("broken") => Authentication::Internal("the token store is down".into()),
            Some(token) => Authentication::Authenticated(UserPrincipal {
                user_id: token.to_owned(),
            }),
            None => Authentication::Denied(UserDenial::ApiUnauthenticated),
        }
    }

    async fn authenticate_stripe(
        &self,
        request: AuthenticateStripe<'_>,
    ) -> Authentication<WebhookCaller, StripeDenial> {
        Authentication::Authenticated(WebhookCaller {
            account: String::from_utf8_lossy(request.raw_body).into_owned(),
            signing_secret: None,
            plans: Vec::new(),
            senders: Vec::new(),
        })
    }

    async fn resolve_channel(
        &self,
        request: ResolveChannel<'_>,
    ) -> ScopeResolution<Channel, ScopeChannelDenial> {
        if request.id == "general" {
            return ScopeResolution::Resolved(Channel {
                owner: request.principal.user_id.clone(),
            });
        }

        ScopeResolution::Denied(ScopeChannelDenial::ApiNotFound)
    }

    async fn decide_right_roles(
        &self,
        request: DecideRightRoles<'_, Channel>,
    ) -> Decision<RightRolesDenial> {
        let is_owner = request.channel_scope.owner == request.principal.user_id;

        if is_owner && request.params.allowed.contains(&Role::Owner) {
            return Decision::Allow;
        }

        let pointer = match request.purpose {
            Purpose::Field { pointer, .. } => Some(pointer.to_owned()),
            _ => None,
        };

        Decision::Deny(RightRolesDenial::ApiForbidden(ApiForbiddenParams {
            pointer,
        }))
    }

    async fn decide_right_tasks_read(
        &self,
        _: DecideRightTasksRead<'_, Channel>,
    ) -> Decision<RightTasksReadDenial> {
        Decision::Allow
    }

    async fn decide_right_tasks_update(
        &self,
        request: DecideRightTasksUpdate<'_, Channel>,
    ) -> Decision<RightTasksUpdateDenial> {
        let subject: &str = request.subject_id;

        if subject == "mine" {
            return Decision::Allow;
        }

        Decision::Deny(RightTasksUpdateDenial::ApiNotFound)
    }

    async fn decide_right_tasks_see_effort(
        &self,
        _: DecideRightTasksSeeEffort<'_, Channel>,
    ) -> Decision<RightTasksSeeEffortDenial> {
        Decision::Allow
    }

    async fn decide_right_preferences_digest(
        &self,
        _: DecideRightPreferencesDigest<'_>,
    ) -> Decision<RightPreferencesDigestDenial> {
        Decision::Allow
    }

    async fn decide_right_visits(
        &self,
        request: DecideRightVisits<'_, Channel>,
    ) -> Decision<RightVisitsDenial> {
        let is_known = request.principal.is_some()
            && request.channel_scope.is_some()
            && request.subject_id.is_some();

        if is_known {
            return Decision::Allow;
        }

        Decision::Deny(RightVisitsDenial::ApiForbidden(ApiForbiddenParams {
            pointer: None,
        }))
    }

    async fn decide_rule_recent_auth(
        &self,
        request: DecideRuleRecentAuth<'_, Channel>,
    ) -> Decision<RuleRecentAuthDenial> {
        let is_purge = matches!(request.params.intent, ReauthIntent::PurgeTask);

        if is_purge && request.proof == "fresh" {
            return Decision::Allow;
        }

        Decision::Deny(RuleRecentAuthDenial::ApiReauthenticationRequired)
    }

    async fn decide_rule_throttle(
        &self,
        request: DecideRuleThrottle<'_, Channel>,
    ) -> Decision<RuleThrottleDenial> {
        if request.bucket.limit == Some(REQUESTS_PER_WINDOW) {
            return Decision::Allow;
        }

        Decision::Deny(RuleThrottleDenial::ApiRateLimited(ApiRateLimitedParams {
            retry_after_ms: 1500,
        }))
    }
}

fn answer_of<Answer>(hook: impl Future<Output = Answer>) -> Result<Answer, Box<dyn Error>> {
    match pin!(hook).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => Ok(answer),
        Poll::Pending => Err("the hook waits".into()),
    }
}

/// Checks the status, the `Retry-After` header and the body the boundary answers a refusal with.
fn assert_refused<Allowed>(
    answer: Result<Allowed, Failure>,
    status: u16,
    retry_after: Option<&str>,
    body: &str,
) -> TestResult {
    let failure = answer.err().ok_or("the hook allows the request")?;
    let reply = OPERATION.failure_reply(failure);
    let (sent_status, headers, sent_body) = reply.reply.into_parts();

    let sent_retry_after = headers
        .iter()
        .find(|(name, _)| *name == "retry-after")
        .map(|(_, value)| value);

    assert!(reply.unexpected.is_none());
    assert_eq!(sent_status, status);
    assert_eq!(sent_retry_after, retry_after.map(str::as_bytes));
    assert_eq!(String::from_utf8(sent_body)?, body);

    Ok(())
}

fn user(user_id: &str) -> UserPrincipal {
    UserPrincipal {
        user_id: user_id.to_owned(),
    }
}

fn authentication(
    token: &str,
) -> Result<Authentication<UserPrincipal, UserDenial>, Box<dyn Error>> {
    let authorization = format!("Bearer {token}");
    let headers: Headers = [("authorization", authorization.as_str())]
        .into_iter()
        .collect();
    let credentials = USER
        .credentials(&headers)
        .map_err(|failure| format!("{failure:?}"))?
        .ok_or("the request has no credentials")?;

    answer_of(AppHooks.authenticate_user(AuthenticateUser {
        operation: "createTask",
        request: &VIEW,
        credentials: &credentials,
    }))
}

#[test]
fn an_identity_gives_its_principal() -> TestResult {
    let caller = authentication("ada")?
        .into_result()
        .map_err(|failure| format!("{failure:?}"))?;
    let webhook = answer_of(AppHooks.authenticate_stripe(AuthenticateStripe {
        operation: "payments",
        request: &VIEW,
        raw_body: b"acct_1",
    }))?
    .into_result()
    .map_err(|failure| format!("{failure:?}"))?;

    assert_eq!(caller.user_id, "ada");
    assert_eq!(webhook.account, "acct_1");

    Ok(())
}

#[test]
fn a_hook_that_fails_answers_the_api_s_500() -> TestResult {
    let failure = authentication("broken")?
        .into_result()
        .err()
        .ok_or("the caller is let in")?;
    let reply = OPERATION.failure_reply(failure);
    let cause = reply.unexpected.ok_or("the cause is lost")?;
    let error = OPERATION.unexpected_error("POST", VIEW.path, &cause);

    assert_eq!(reply.reply.status(), 500);
    assert_eq!(cause.to_string(), "the token store is down");
    // The app writes no hook of its own: the default one logs.
    AppHooks.on_unexpected_error(error);

    Ok(())
}

#[test]
fn a_scope_is_the_app_s_value_or_its_denial() -> TestResult {
    let principal = user("ada");
    let resolve = |id| {
        answer_of(AppHooks.resolve_channel(ResolveChannel {
            operation: "createTask",
            request: &VIEW,
            id,
            principal: &principal,
        }))
    };
    let channel = resolve("general")?
        .into_result()
        .map_err(|failure| format!("{failure:?}"))?;

    assert_eq!(channel.owner, "ada");
    assert_refused(
        resolve("other")?.into_result(),
        404,
        None,
        r#"{"code":"api.not_found"}"#,
    )
}

#[test]
fn a_context_holds_the_caller_and_the_scopes_of_its_operation() -> TestResult {
    let scoped: CreateTaskContext<Channel> = CreateTaskContext {
        principal: user("ada"),
        channel_scope: Channel {
            owner: "ada".to_owned(),
        },
    };
    let unscoped = DeleteDraftContext {
        principal: user("ada"),
    };
    let HealthContext {} = HealthContext {};

    assert_eq!(scoped.principal.user_id, scoped.channel_scope.owner);
    assert_eq!(unscoped.principal.user_id, "ada");

    Ok(())
}

#[test]
fn a_right_is_decided_on_its_scope_and_its_parameters() -> TestResult {
    let channel = Channel {
        owner: "ada".to_owned(),
    };
    let params = RolesParams {
        allowed: vec![Role::Owner],
    };
    let decide = |principal: &UserPrincipal| {
        answer_of(AppHooks.decide_right_roles(DecideRightRoles {
            operation: "createTask",
            request: &VIEW,
            principal,
            params: &params,
            channel_scope: &channel,
            purpose: Purpose::Field {
                pointer: "/effort",
                direction: seampact_runtime::FieldDirection::Input,
            },
        }))
    };

    assert!(decide(&user("ada"))?.into_result().is_ok());
    assert_refused(
        decide(&user("bob"))?.into_result(),
        403,
        None,
        r#"{"code":"api.forbidden","pointer":"/effort"}"#,
    )
}

#[test]
fn a_right_on_a_resource_has_its_id() -> TestResult {
    let decision = answer_of(AppHooks.decide_right_tasks_update(DecideRightTasksUpdate {
        operation: "updateTask",
        request: &VIEW,
        principal: &user("ada"),
        subject_id: "theirs",
        channel_scope: &Channel {
            owner: "ada".to_owned(),
        },
        purpose: Purpose::Route,
    }))?;

    assert_refused(
        decision.into_result(),
        404,
        None,
        r#"{"code":"api.not_found"}"#,
    )
}

/// A public operation asks the right too, without a scope and without a subject.
#[test]
fn a_right_some_operation_asks_of_a_guest_has_options() -> TestResult {
    let decision = answer_of(AppHooks.decide_right_visits(DecideRightVisits {
        operation: "health",
        request: &VIEW,
        principal: None,
        subject_id: None,
        channel_scope: None,
        purpose: Purpose::Route,
    }))?;

    assert_refused(
        decision.into_result(),
        403,
        None,
        r#"{"code":"api.forbidden"}"#,
    )
}

#[test]
fn a_rule_reads_the_proof_of_the_caller() -> TestResult {
    let decide = |proof| {
        answer_of(AppHooks.decide_rule_recent_auth(DecideRuleRecentAuth {
            operation: "purgeTask",
            request: &VIEW,
            principal: &user("ada"),
            params: &RecentAuthParams {
                intent: ReauthIntent::PurgeTask,
            },
            proof,
            channel_scope: &Channel {
                owner: "ada".to_owned(),
            },
        }))
    };

    assert!(decide("fresh")?.into_result().is_ok());
    assert_refused(
        decide("stale")?.into_result(),
        401,
        None,
        r#"{"code":"api.reauthentication_required"}"#,
    )
}

#[test]
fn the_denial_of_a_throttle_repeats_its_delay_in_a_header() -> TestResult {
    let decide = |limit| {
        answer_of(AppHooks.decide_rule_throttle(DecideRuleThrottle {
            operation: "createTask",
            request: &VIEW,
            principal: &user("ada"),
            bucket: &ThrottleBucket {
                id: "write",
                key: "ada".to_owned(),
                limit,
                window: Some(Duration::from_secs(60)),
            },
            channel_scope: &Channel {
                owner: "ada".to_owned(),
            },
        }))
    };

    assert!(decide(Some(REQUESTS_PER_WINDOW))?.into_result().is_ok());
    assert_refused(
        decide(None)?.into_result(),
        429,
        Some("2"),
        r#"{"code":"api.rate_limited","retryAfterMs":1500}"#,
    )
}
