//! What an app sets on its generated router, and what stops it from starting.

use std::error::Error;
use std::net::SocketAddr;

use axum::extract::{ConnectInfo, Request};
use axum::http::request::Parts;
use seampact_axum::{BootError, Options, VERSION};
use seampact_runtime::{
    AbsentMember, ApiContract, ErrorContract, ErrorFormat, ObjectTemplate, Template, UrlForm,
};

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[])),
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &INTERNAL);

fn request_parts() -> Result<Parts, Box<dyn Error>> {
    let request = Request::builder()
        .header("x-forwarded-for", "203.0.113.7")
        .body(())?;

    Ok(request.into_parts().0)
}

#[test]
fn the_client_address_is_the_peer_until_the_app_says_otherwise() -> Result<(), Box<dyn Error>> {
    let mut parts = request_parts()?;
    assert_eq!(Options::new().client_address(&parts), None);

    let peer: SocketAddr = "192.0.2.1:50000".parse()?;
    parts.extensions.insert(ConnectInfo(peer));
    assert_eq!(
        Options::new().client_address(&parts).as_deref(),
        Some("192.0.2.1")
    );

    let behind_a_proxy = Options::new().with_client_address(|parts| {
        let forwarded = parts.headers.get("x-forwarded-for")?.to_str().ok()?;

        Some(forwarded.to_owned())
    });
    assert_eq!(
        behind_a_proxy.client_address(&parts).as_deref(),
        Some("203.0.113.7")
    );

    Ok(())
}

#[test]
fn a_start_reports_every_problem_at_once() {
    let mut check = Options::new()
        .with_public_origin("https://api.example.com/")
        .boot_check(&API, "9.9.9", UrlForm::Absolute);
    check.add_problem("a problem of the router");

    let BootError { api, problems, .. } = check.finish().expect_err("four problems");
    assert_eq!(api, "tasks");

    let expected = [
        "seampact-runtime is at",
        "seampact-axum is at",
        "the public origin 'https://api.example.com/' has a path",
        "a problem of the router",
    ];
    assert_eq!(problems.len(), expected.len(), "{problems:?}");

    for (problem, text) in problems.iter().zip(expected) {
        assert!(problem.contains(text), "{text} expected: {problem}");
    }
}

#[test]
fn the_public_origin_goes_with_absolute_urls_only() {
    let with_origin = Options::new().with_public_origin("https://api.example.com");
    let cases = [
        (&with_origin, UrlForm::Absolute, true),
        (&with_origin, UrlForm::Relative, false),
        (&Options::new(), UrlForm::Absolute, false),
        (&Options::new(), UrlForm::Relative, true),
    ];

    for (options, urls, starts) in cases {
        let checked = options.boot_check(&API, VERSION, urls).finish();
        assert_eq!(checked.is_ok(), starts, "{options:?} under {urls:?}");
    }
}
