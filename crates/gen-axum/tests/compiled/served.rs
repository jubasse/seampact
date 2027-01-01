//! Compiled by `router_module.rs` beside the generated modules: an app behind two generated routers.

use std::error::Error;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, StatusCode, Uri};
use axum::response::IntoResponse;
use seampact_axum::Options;
use seampact_runtime::{Authentication, RequestPart, UnexpectedError, Violation};
use serde_json::{Value, json};
use served_api::tasks::handlers::*;
use served_api::tasks::hooks::*;
use served_api::tasks::operations::*;
use served_api::tasks::router::{not_served, router};
use served_api::tasks::rules::{InputRuleResult, TasksInputRules};
use served_api::tasks::schemas::{Channel, Draft, Health, UserPrincipal, WebhookCaller};
use tower::ServiceExt;

const DRAFT: &str = "/tasks-service/v1/me/drafts/0b5c1f4e-6b0a-4c55-9d5c-0f1f3a2b4c5d";
const PAYMENTS: &str = "/tasks-service/v1/hooks/payments";
const EVENT: &str = r#"{"id":"e1","type":"paid","data":{}}"#;

/// The credentials of the users, whose ids are UUIDs.
const ADA: &str = "Bearer 00000000-0000-4000-8000-000000000001";
const NOBODY: &str = "Bearer 00000000-0000-4000-8000-000000000002";
const BROKEN: &str = "Bearer 00000000-0000-4000-8000-000000000003";
const PANICS: &str = "Bearer 00000000-0000-4000-8000-000000000004";

type TestResult = Result<(), Box<dyn Error>>;

struct App;

fn draft(draft_id: String, body: String) -> Draft {
    Draft { draft_id, body }
}

impl DraftsEndpoints for App {
    async fn get_draft(
        &self,
        context: GetDraftContext,
        input: GetDraftInput,
    ) -> Result<GetDraftResult, GetDraftErrors> {
        match format!("Bearer {}", context.principal.user_id).as_str() {
            NOBODY => Err(GetDraftErrors::ApiNotFound),
            BROKEN => Err(GetDraftErrors::Internal("the database is gone".into())),
            PANICS => panic!("no draft"),
            _ => Ok(draft(input.path.draft_id, "of the caller".to_owned()).into()),
        }
    }

    async fn into(&self, _: IntoContext, input: IntoInput) -> Result<IntoResult, IntoErrors> {
        Ok(draft(input.path.draft, "from into".to_owned()).into())
    }

    async fn llllllllllllllllllllllllllllllllllllllllllllllllllllllllllll(
        &self,
        _: LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllContext,
        input: LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllInput,
    ) -> Result<
        LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllResult,
        LlllllllllllllllllllllllllllllllllllllllllllllllllllllllllllErrors,
    > {
        Ok(draft(input.path.draft_id, "a copy".to_owned()).into())
    }
}

impl ChannelsEndpoints for App {
    /// One channel, named after the limit the handler is served, and a cursor for more.
    async fn list_channels(
        &self,
        _: ListChannelsContext,
        input: ListChannelsInput,
    ) -> Result<ListChannelsResult, ListChannelsErrors> {
        let limit = input.query.limit.unwrap_or_default();
        let channel = Channel {
            channel_id: "c1".to_owned(),
            name: format!("limit {limit}"),
        };

        Ok(ListChannelsPage {
            items: vec![channel],
            next_cursor: Some("c2".to_owned()),
        }
        .into())
    }
}

impl PreferencesEndpoints for App {
    async fn get_preferences(
        &self,
        _: GetPreferencesContext,
        _: GetPreferencesInput,
    ) -> Result<GetPreferencesResult, GetPreferencesErrors> {
        Err(GetPreferencesErrors::ApiNotFound)
    }
}

impl AppEndpoints for App {
    async fn health(&self, _: HealthContext, _: HealthInput) -> Result<HealthResult, HealthErrors> {
        let status = "up".to_owned();

        Ok(Health { status }.into())
    }

    async fn clone(&self, _: CloneContext, _: CloneInput) -> Result<CloneResult, CloneErrors> {
        let status = "from clone".to_owned();

        Ok(Health { status }.into())
    }
}

impl HooksEndpoints for App {
    async fn payments(
        &self,
        context: PaymentsContext,
        input: PaymentsInput,
    ) -> Result<PaymentsResult, PaymentsErrors> {
        assert_eq!(context.principal.account, format!("signed {EVENT}"));
        assert_eq!(input.body.id, "e1");

        Ok(PaymentsResult::Status204(PaymentsResponse204 {}))
    }
}

/// Takes the token as the user's id, and the signature `valid`.
#[derive(Default)]
struct Hooks {
    unexpected: Arc<Mutex<Vec<String>>>,
}

impl TasksHooks for Hooks {
    async fn authenticate_user(
        &self,
        request: AuthenticateUser<'_>,
    ) -> Authentication<UserPrincipal, UserDenial> {
        let header = request.request.headers().get("authorization");
        let token = header
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "));

        match token {
            Some(user_id) if user_id != "expired" => Authentication::Authenticated(UserPrincipal {
                user_id: user_id.to_owned(),
            }),
            _ => Authentication::Denied(UserDenial::ApiUnauthenticated),
        }
    }

    async fn authenticate_stripe(
        &self,
        request: AuthenticateStripe<'_>,
    ) -> Authentication<WebhookCaller, StripeDenial> {
        let signature = request.request.headers().get("stripe-signature");

        if signature.is_none_or(|signature| signature != "valid") {
            return Authentication::Denied(StripeDenial::ApiUnauthenticated);
        }

        Authentication::Authenticated(WebhookCaller {
            account: format!("signed {}", String::from_utf8_lossy(request.raw_body)),
        })
    }

    fn on_unexpected_error(&self, error: UnexpectedError<'_>) {
        if let Ok(mut unexpected) = self.unexpected.lock() {
            unexpected.push(error.cause.to_string());
        }
    }
}

struct Rules;

impl TasksInputRules for Rules {
    async fn into(&self, input: &IntoInput) -> InputRuleResult {
        if input.path.draft.starts_with('f') {
            return Ok(vec![Violation::new(RequestPart::Path, "/draft", "frozen")]);
        }

        Ok(Vec::new())
    }
}

struct Answer {
    status: u16,
    /// The methods the path serves, in the order of the alphabet.
    allowed: Vec<String>,
    /// The `Link` header of a page.
    link: Option<String>,
    body: Value,
    /// What the app was told of an unexpected error.
    unexpected: Vec<String>,
}

/// The app of the second router.
mod visitors {
    use seampact_axum::Options;
    use seampact_runtime::{Authentication, BootError, Decision};
    use served_api::welcome::handlers::WelcomeEndpoints;
    use served_api::welcome::hooks::{
        AuthenticateUser, DecideRightHint, DecideRightSecret, RightHintDenial, RightSecretDenial,
        TasksOptionalAuthHooks, UserDenial,
    };
    use served_api::welcome::operations::*;
    use served_api::welcome::router;
    use served_api::welcome::rules::TasksOptionalAuthInputRules;
    use served_api::welcome::schemas::{Greeting, Tip, UserPrincipal};

    struct App;

    impl WelcomeEndpoints for App {
        async fn greeting(
            &self,
            _: GreetingContext,
            _: GreetingInput,
        ) -> Result<GreetingResult, GreetingErrors> {
            Ok(Greeting { signed_in: false }.into())
        }

        async fn strict_greeting(
            &self,
            _: StrictGreetingContext,
            _: StrictGreetingInput,
        ) -> Result<StrictGreetingResult, StrictGreetingErrors> {
            Ok(Greeting { signed_in: false }.into())
        }

        async fn strict_tip(
            &self,
            _: StrictTipContext,
            _: StrictTipInput,
        ) -> Result<StrictTipResult, StrictTipErrors> {
            Ok(empty_tip().into())
        }

        async fn tip(&self, _: TipContext, _: TipInput) -> Result<TipResult, TipErrors> {
            Ok(empty_tip().into())
        }
    }

    fn empty_tip() -> Tip {
        Tip {
            tip_id: String::new(),
            secret: None,
            hint: None,
        }
    }

    struct Hooks;

    impl TasksOptionalAuthHooks for Hooks {
        async fn authenticate_user(
            &self,
            _: AuthenticateUser<'_>,
        ) -> Authentication<UserPrincipal, UserDenial> {
            Authentication::Denied(UserDenial::ApiUnauthenticated)
        }

        async fn decide_right_secret(
            &self,
            _: DecideRightSecret<'_>,
        ) -> Decision<RightSecretDenial> {
            Decision::Allow
        }

        async fn decide_right_hint(&self, _: DecideRightHint<'_>) -> Decision<RightHintDenial> {
            Decision::Allow
        }
    }

    struct Rules;

    impl TasksOptionalAuthInputRules for Rules {}

    pub(super) fn router() -> Result<axum::Router<u8>, BootError> {
        router::router(App, Hooks, Rules, Options::new())
    }
}

/// The fallback of the app, which owns the paths no api has.
async fn unknown_path(uri: Uri) -> Response<Body> {
    not_served(&uri)
        .or_else(|| served_api::welcome::router::not_served(&uri))
        .unwrap_or_else(|| (StatusCode::GONE, r#""a page of the app""#).into_response())
}

/// The answer to one request, through an app of another state.
async fn answer(
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &'static str,
) -> Result<Answer, Box<dyn Error>> {
    let hooks = Hooks::default();
    let unexpected = Arc::clone(&hooks.unexpected);
    let app: Router = Router::new()
        .merge(router(App, hooks, Rules, Options::new())?)
        .merge(visitors::router()?)
        .fallback(unknown_path)
        .with_state(7_u8);
    let mut request = Request::builder().method(method).uri(path);

    for (name, value) in headers {
        request = request.header(*name, *value);
    }

    let response: Response<Body> = app.oneshot(request.body(Body::from(body))?).await?;
    let status = response.status().as_u16();
    let allow = response.headers().get("allow");
    let mut allowed: Vec<String> = match allow {
        Some(methods) => methods.to_str()?.split(',').map(str::to_owned).collect(),
        None => Vec::new(),
    };

    allowed.sort();

    let link = match response.headers().get("link") {
        Some(links) => Some(links.to_str()?.to_owned()),
        None => None,
    };

    let bytes = to_bytes(response.into_body(), usize::MAX).await?;
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes)?
    };
    let unexpected = unexpected.lock().map_err(|error| error.to_string())?;

    Ok(Answer {
        status,
        allowed,
        link,
        body,
        unexpected: unexpected.to_vec(),
    })
}

/// Asserts the status of an answer and the code of its error, and that the app heard of no unexpected error.
fn assert_refused(answer: &Answer, status: u16, code: &str) {
    assert_eq!(answer.status, status, "{}", answer.body);
    assert!(answer.body.to_string().contains(code), "{}", answer.body);
    assert_eq!(answer.unexpected, [""; 0]);
}

#[tokio::test]
async fn a_public_operation_answers_without_a_credential() -> TestResult {
    let answer = answer("GET", "/tasks-service/v1/health", &[], "").await?;

    assert_eq!(
        (answer.status, answer.body),
        (200, json!({ "status": "up" }))
    );

    Ok(())
}

#[tokio::test]
async fn a_page_is_served_with_its_link_and_the_limit_the_handler_is_handed() -> TestResult {
    let path = "/tasks-service/v1/channels";

    for (query, served, next) in [
        ("", "limit 2", "<?cursor=c2>; rel=\"next\""),
        ("?limit=1", "limit 1", "<?limit=1&cursor=c2>; rel=\"next\""),
        ("?limit=500", "limit 3", "<?limit=500&cursor=c2>; rel=\"next\""),
    ] {
        let sent = format!("{path}{query}");
        let answer = answer("GET", &sent, &[("authorization", ADA)], "").await?;

        assert_eq!(
            (answer.status, answer.body),
            (200, json!([{ "channelId": "c1", "name": served }])),
            "{query:?}"
        );
        assert_eq!(answer.link.as_deref(), Some(next), "{query:?}");
    }

    for query in ["?limit=0", "?limit=x"] {
        let sent = format!("{path}{query}");
        let refused = answer("GET", &sent, &[("authorization", ADA)], "").await?;

        assert_refused(&refused, 400, "api.schema_invalid");
        assert!(
            refused.body.to_string().contains(r#""pointer":"/limit""#),
            "{query}: {}",
            refused.body
        );
    }

    Ok(())
}

#[tokio::test]
async fn an_accepted_caller_reaches_the_handler_with_the_input() -> TestResult {
    let answer = answer("GET", DRAFT, &[("authorization", ADA)], "").await?;
    let draft_id = DRAFT.rsplit('/').next();

    assert_eq!(
        (answer.status, answer.body),
        (200, json!({ "draftId": draft_id, "body": "of the caller" }))
    );

    Ok(())
}

#[tokio::test]
async fn a_missing_or_denied_credential_is_the_401() -> TestResult {
    assert_refused(
        &answer("GET", DRAFT, &[], "").await?,
        401,
        "api.unauthenticated",
    );

    let expired = [("authorization", "Bearer expired")];

    assert_refused(
        &answer("GET", DRAFT, &expired, "").await?,
        401,
        "api.unauthenticated",
    );

    Ok(())
}

#[tokio::test]
async fn a_signed_operation_reads_the_bytes_of_its_body() -> TestResult {
    let json = ("content-type", "application/json");
    let valid = ("stripe-signature", "valid");
    let accepted = answer("POST", PAYMENTS, &[json, valid], EVENT).await?;

    assert_eq!(accepted.status, 204, "{:?}", accepted.unexpected);
    assert_refused(
        &answer("POST", PAYMENTS, &[json], EVENT).await?,
        401,
        "api.unauthenticated",
    );
    assert_refused(
        &answer("POST", PAYMENTS, &[json, valid], "{}").await?,
        400,
        "api.schema_invalid",
    );
    assert_refused(
        &answer(
            "POST",
            PAYMENTS,
            &[("content-type", "text/plain"), valid],
            EVENT,
        )
        .await?,
        415,
        "api.unsupported_media_type",
    );

    Ok(())
}

#[tokio::test]
async fn an_operation_named_as_a_method_of_the_standard_library_reaches_the_app() -> TestResult {
    let ada = [("authorization", ADA)];
    let into = answer("PUT", DRAFT, &ada, "").await?;

    assert_eq!(
        (into.status, &into.body["body"]),
        (200, &json!("from into"))
    );

    let clone = answer("POST", "/tasks-service/v1/health", &[], "").await?;

    assert_eq!(
        (clone.status, clone.body),
        (200, json!({ "status": "from clone" }))
    );

    let copy = answer("GET", &format!("{DRAFT}/copy"), &ada, "").await?;

    assert_eq!((copy.status, &copy.body["body"]), (200, &json!("a copy")));

    Ok(())
}

#[tokio::test]
async fn a_rule_of_the_app_refuses_the_input() -> TestResult {
    let frozen = DRAFT.replace("0b5c1f4e", "fb5c1f4e");
    let answer = answer("PUT", &frozen, &[("authorization", ADA)], "").await?;

    assert_refused(&answer, 400, "app.frozen");

    Ok(())
}

#[tokio::test]
async fn an_error_the_contract_declares_is_no_unexpected_one() -> TestResult {
    let nobody = [("authorization", NOBODY)];

    assert_refused(
        &answer("GET", DRAFT, &nobody, "").await?,
        404,
        "api.not_found",
    );

    Ok(())
}

#[tokio::test]
async fn an_undeclared_error_and_a_panic_are_the_500_the_app_hears_of() -> TestResult {
    for (user, cause) in [
        (BROKEN, "the database is gone"),
        (PANICS, "the app's code panicked: no draft"),
    ] {
        let answer = answer("GET", DRAFT, &[("authorization", user)], "").await?;

        assert_eq!(answer.status, 500, "{}", answer.body);
        assert!(!answer.body.to_string().contains(cause), "{}", answer.body);
        assert_eq!(answer.unexpected, [cause]);
    }

    Ok(())
}

#[tokio::test]
async fn a_method_the_path_does_not_serve_is_the_404_of_the_path_with_those_it_does() -> TestResult
{
    let not_found = json!("api.not_found");

    for method in ["DELETE", "POST", "OPTIONS"] {
        let answer = answer(method, DRAFT, &[], "").await?;

        assert_eq!((answer.status, &answer.body["code"]), (404, &not_found));
        assert_eq!(answer.allowed, ["GET", "HEAD", "PUT"], "{method}");
        assert_eq!(answer.unexpected, [""; 0]);
    }

    let one_operation = answer("POST", &format!("{DRAFT}/copy"), &[], "").await?;

    assert_eq!(one_operation.status, 404);
    assert_eq!(one_operation.body["code"], not_found);
    assert_eq!(one_operation.allowed, ["GET", "HEAD"]);

    Ok(())
}

#[tokio::test]
async fn a_path_no_operation_has_is_answered_by_the_api_whose_prefix_it_has() -> TestResult {
    let of_tasks = answer("GET", "/tasks-service/v1/unknown", &[], "").await?;
    let of_visitors = answer("GET", "/welcome/v1/unknown", &[], "").await?;
    let greeting = answer("GET", "/welcome/v1/greeting", &[], "").await?;

    assert_eq!(of_tasks.status, 404);
    assert_eq!(of_tasks.body["code"], "api.not_found");
    assert_eq!((of_visitors.status, of_visitors.body), (404, Value::Null));
    assert_eq!(greeting.status, 200, "{}", greeting.body);

    // The prefix without its mount is a path of the app.
    for path in ["/v1/unknown", "/tasks-service", "/about"] {
        let answer = answer("GET", path, &[], "").await?;

        assert_eq!(answer.status, 410, "{path}: {}", answer.body);
    }

    Ok(())
}
