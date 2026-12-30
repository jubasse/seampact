//! Compiled by `router_module.rs` beside the generated modules: an app whose callers may be guests.

use std::error::Error;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use seampact_axum::Options;
use seampact_runtime::Authentication;
use serde_json::{Value, json};
use served_api::welcome::handlers::WelcomeEndpoints;
use served_api::welcome::hooks::{AuthenticateUser, TasksOptionalAuthHooks, UserDenial};
use served_api::welcome::operations::*;
use served_api::welcome::router::router;
use served_api::welcome::rules::TasksOptionalAuthInputRules;
use served_api::welcome::schemas::{Greeting, UserPrincipal};
use tower::ServiceExt;

/// A guest of this route may bring a credential the hook denies.
const GREETING: &str = "/welcome/v1/greeting";
/// A guest of this route brings no credential.
const STRICT_GREETING: &str = "/welcome/v1/strict-greeting";
const ADA: &str = "Bearer 00000000-0000-4000-8000-000000000001";
const REFUSED: &str = "Bearer refused";
/// The hook cannot tell whose it is.
const UNREADABLE: &str = "Bearer unreadable";
/// The hook answers a principal that breaks its schema.
const BROKEN: &str = "Bearer broken";

type TestResult = Result<(), Box<dyn Error>>;

struct App;

impl WelcomeEndpoints for App {
    async fn greeting(
        &self,
        context: GreetingContext,
        _: GreetingInput,
    ) -> Result<GreetingResult, GreetingErrors> {
        let signed_in = context.principal.is_some();

        Ok(Greeting { signed_in }.into())
    }

    async fn strict_greeting(
        &self,
        context: StrictGreetingContext,
        _: StrictGreetingInput,
    ) -> Result<StrictGreetingResult, StrictGreetingErrors> {
        let signed_in = context.principal.is_some();

        Ok(Greeting { signed_in }.into())
    }
}

struct Hooks;

impl TasksOptionalAuthHooks for Hooks {
    async fn authenticate_user(
        &self,
        request: AuthenticateUser<'_>,
    ) -> Authentication<UserPrincipal, UserDenial> {
        let header = request.request.headers().get("authorization");
        let token = header
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();

        match token {
            REFUSED => Authentication::Denied(UserDenial::ApiUnauthenticated),
            UNREADABLE => Authentication::Internal("the sessions are gone".into()),
            _ => Authentication::Authenticated(UserPrincipal {
                user_id: token.trim_start_matches("Bearer ").to_owned(),
            }),
        }
    }
}

struct Rules;

impl TasksOptionalAuthInputRules for Rules {}

/// The status and the body of the answer to a caller with `credential`.
async fn answer(
    path: &str,
    credential: Option<&str>,
) -> Result<(u16, Value), Box<dyn Error>> {
    let app: Router = router(App, Hooks, Rules, Options::new())?;
    let mut request = Request::builder().uri(path);

    if let Some(credential) = credential {
        request = request.header("authorization", credential);
    }

    let response = app.oneshot(request.body(Body::empty())?).await?;
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await?;

    Ok((status, serde_json::from_slice(&bytes)?))
}

#[tokio::test]
async fn a_caller_without_a_credential_is_a_guest() -> TestResult {
    for path in [GREETING, STRICT_GREETING] {
        let guest = answer(path, None).await?;

        assert_eq!(guest, (200, json!({ "signedIn": false })), "{path}");
    }

    Ok(())
}

#[tokio::test]
async fn an_accepted_caller_is_the_handlers() -> TestResult {
    for path in [GREETING, STRICT_GREETING] {
        let caller = answer(path, Some(ADA)).await?;

        assert_eq!(caller, (200, json!({ "signedIn": true })), "{path}");
    }

    Ok(())
}

#[tokio::test]
async fn a_refused_credential_is_a_guest_only_where_the_contract_says_so() -> TestResult {
    let guest = answer(GREETING, Some(REFUSED)).await?;
    let (status, body) = answer(STRICT_GREETING, Some(REFUSED)).await?;

    assert_eq!(guest, (200, json!({ "signedIn": false })));
    assert_eq!((status, &body["code"]), (401, &json!("api.unauthenticated")));

    Ok(())
}

#[tokio::test]
async fn a_hook_that_fails_makes_no_guest() -> TestResult {
    for path in [GREETING, STRICT_GREETING] {
        for credential in [UNREADABLE, BROKEN] {
            let (status, body) = answer(path, Some(credential)).await?;

            assert_eq!(status, 500, "{path} {credential} {body}");
        }
    }

    Ok(())
}
