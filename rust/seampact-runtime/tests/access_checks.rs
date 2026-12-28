//! Steps 2 to 5 of the check order: the credentials of a request, and what the app's access hooks answer.

use seampact_runtime::{
    AbsentMember, ApiContract, Authentication, CredentialLocation, CredentialSource, Credentials,
    Decision, ErrorContract, ErrorFormat, Failure, Headers, IdentityContract, Issue, Issues,
    ObjectTemplate, OperationContract, RefusalContract, RefusalRole, RequestPart, ScopeResolution,
    Template,
};

static SOURCES: &[CredentialSource] = &[
    CredentialSource::new("token", CredentialLocation::Bearer),
    CredentialSource::new("session", CredentialLocation::Cookie("sid")),
    CredentialSource::new("apiKey", CredentialLocation::Header("X-Api-Key")),
];
static READER: IdentityContract = IdentityContract::new("user", "UserPrincipal", SOURCES);
static WRITER: IdentityContract = READER.with_csrf_header("X-CSRF-Token");

static FORMAT: ErrorFormat = ErrorFormat::new(
    "application/json",
    Template::Object(ObjectTemplate::new(&[])),
    AbsentMember::Omitted,
);
static INTERNAL: ErrorContract = ErrorContract::new("api.internal", 500, "failed");
static UNAUTHENTICATED: ErrorContract =
    ErrorContract::new("api.unauthenticated", 401, "unauthenticated");
static CSRF_INVALID: ErrorContract = ErrorContract::new("api.csrfInvalid", 403, "forbidden");
static BANNED: ErrorContract = ErrorContract::new("users.banned", 418, "forbidden");
static API: ApiContract = ApiContract::new("tasks", &["/v1"], &FORMAT, &INTERNAL);
static OPERATION: OperationContract = OperationContract::new(
    &API,
    "updateTask",
    &FORMAT,
    &[
        RefusalContract::new(RefusalRole::Unauthenticated, &UNAUTHENTICATED),
        RefusalContract::new(RefusalRole::CsrfInvalid, &CSRF_INVALID),
    ],
);

/// The denial enum the generator writes for a hook.
#[derive(Debug)]
enum UserDenial {
    Banned,
}

impl From<UserDenial> for Failure {
    fn from(denial: UserDenial) -> Self {
        match denial {
            UserDenial::Banned => Self::declared(&BANNED),
        }
    }
}

fn status<Answer>(result: Result<Answer, Failure>) -> Option<u16> {
    result
        .err()
        .map(|failure| OPERATION.failure_reply(failure).reply.status())
}

type Fields = &'static [(&'static str, &'static str)];

/// The token, the session and the key of a request.
type Carried<'request> = [Option<&'request str>; 3];

fn carried(credentials: &Credentials) -> Carried<'_> {
    ["token", "session", "apiKey"].map(|scheme| credentials.get(scheme))
}

#[test]
fn each_credential_is_read_where_its_scheme_puts_it() {
    let cases: [(Fields, Carried<'_>); 7] = [
        (
            &[("Authorization", "Bearer a.b")],
            [Some("a.b"), None, None],
        ),
        (
            &[("authorization", "bEARER   a b")],
            [Some("a b"), None, None],
        ),
        (&[("x-api-key", "k1")], [None, None, Some("k1")]),
        (
            &[("cookie", "a=1; sid = s=1 ;sid=2")],
            [None, Some("s=1"), None],
        ),
        (
            &[("cookie", "a=1"), ("cookie", "sid=s1")],
            [None, Some("s1"), None],
        ),
        (
            &[("cookie", "sid=s1"), ("authorization", "Bearer t1")],
            [Some("t1"), Some("s1"), None],
        ),
        (
            &[("authorization", "Basic dTpw"), ("x-api-key", "k1")],
            [None, None, Some("k1")],
        ),
    ];

    for (fields, expected) in cases {
        let credentials = READER
            .required_credentials(&Headers::from_iter(fields.iter().copied()))
            .expect("a credential");

        assert_eq!(carried(&credentials), expected, "fields {fields:?}");
    }
}

#[test]
fn a_request_without_a_credential_is_anonymous_or_refused() {
    let cases: [Fields; 12] = [
        &[],
        &[("authorization", "Bearer")],
        &[("authorization", "Basic dTpw")],
        &[("authorization", " Bearer t1")],
        &[("authorization", "Bearers t1")],
        &[("cookie", "sid; SID=1; =2; xsid=3")],
        &[("x-csrf-token", "c1")],
        &[("X-API-KEY", "")],
        &[("x-api-key", ""), ("x-api-key", "")],
        &[("authorization", "Bearer ")],
        &[("cookie", "sid=")],
        &[("cookie", "sid= ; sid=2")],
    ];

    for fields in cases {
        let headers = Headers::from_iter(fields.iter().copied());

        assert_eq!(
            WRITER.credentials(&headers).expect("anonymous"),
            None,
            "fields {fields:?}"
        );
        assert_eq!(
            status(WRITER.required_credentials(&headers)),
            Some(401),
            "fields {fields:?}"
        );
    }
}

#[test]
fn a_write_by_cookie_alone_needs_its_csrf_header() {
    let without = Headers::from_iter([("cookie", "sid=s1")]);
    let empty = Headers::from_iter([("cookie", "sid=s1"), ("x-csrf-token", "")]);
    let with = Headers::from_iter([("cookie", "sid=s1"), ("x-csrf-token", "c1")]);

    assert_eq!(status(WRITER.credentials(&without)), Some(403));
    assert_eq!(status(WRITER.required_credentials(&empty)), Some(403));

    let credentials = WRITER.required_credentials(&with).expect("credentials");

    assert_eq!(credentials.csrf_token(), Some("c1"));
}

#[test]
fn an_empty_credential_does_not_lift_the_csrf_check_of_a_cookie_nor_ask_for_it() {
    let beside_a_cookie: [Fields; 3] = [
        &[("cookie", "sid=s1"), ("x-api-key", "")],
        &[("cookie", "sid=s1"), ("x-api-key", ""), ("x-api-key", "")],
        &[("cookie", "sid=s1"), ("authorization", "Bearer ")],
    ];

    for fields in beside_a_cookie {
        let headers = Headers::from_iter(fields.iter().copied());

        assert_eq!(
            status(WRITER.credentials(&headers)),
            Some(403),
            "fields {fields:?}"
        );
    }

    let empty_cookie = Headers::from_iter([("cookie", "sid="), ("x-api-key", "k1")]);
    let credentials = WRITER
        .required_credentials(&empty_cookie)
        .expect("credentials");

    assert_eq!(carried(&credentials), [None, None, Some("k1")]);
}

#[test]
fn a_csrf_header_is_not_asked_of_a_read_nor_beside_another_credential() {
    let cookie = Headers::from_iter([("cookie", "sid=s1"), ("x-csrf-token", "c1")]);
    let read = READER.required_credentials(&cookie).expect("credentials");

    assert_eq!(read.csrf_token(), None);

    let both = Headers::from_iter([("cookie", "sid=s1"), ("x-api-key", "k1")]);
    let write = WRITER.required_credentials(&both).expect("credentials");

    assert_eq!(write.csrf_token(), None);

    let key = Headers::from_iter([("x-api-key", "k1"), ("x-csrf-token", "c1")]);
    let write = WRITER.required_credentials(&key).expect("credentials");

    assert_eq!(write.csrf_token(), None, "a token no cookie needs");
}

#[test]
fn a_test_builds_the_credentials_a_request_carries() {
    let headers = Headers::from_iter([
        ("cookie", "sid=s1"),
        ("x-api-key", ""),
        ("x-csrf-token", "c1"),
    ]);
    let built = Credentials::new([("session", "s1".to_owned()), ("apiKey", String::new())]);

    assert_eq!(carried(&built), [None, Some("s1"), None]);
    assert_eq!(built.csrf_token(), None);
    assert_eq!(
        built.with_csrf_token("c1"),
        WRITER.required_credentials(&headers).expect("a session")
    );
}

#[test]
fn debug_shows_the_schemes_of_the_credentials_only() {
    let headers = Headers::from_iter([("cookie", "sid=s3cret"), ("x-csrf-token", "t0ken")]);
    let shown = format!("{:?}", WRITER.required_credentials(&headers));

    assert!(shown.contains("session"), "{shown}");
    assert!(
        !shown.contains("s3cret") && !shown.contains("t0ken"),
        "{shown}"
    );
}

#[test]
fn a_principal_off_its_schema_is_the_api_s_500_that_names_no_value() {
    let mut issues = Issues::new();
    issues.push(Issue::new(RequestPart::Body, "/id", "type"));
    issues.push(Issue::new(RequestPart::Body, "/roles/0", "enum"));

    let answer = OPERATION.failure_reply(READER.invalid_principal(&issues));

    assert_eq!(answer.reply.status(), 500);
    assert_eq!(
        answer.unexpected.map(|cause| cause.to_string()).as_deref(),
        Some(
            "the authenticate hook of the identity 'user' answered a principal that does not match its schema \
             'UserPrincipal' (issues at '/id', '/roles/0'). Return a principal of that schema."
        )
    );
}

#[test]
fn a_hook_that_lets_the_caller_go_on_gives_its_value() {
    let authenticated: Authentication<&str, UserDenial> = Authentication::Authenticated("u_1");
    let resolved: ScopeResolution<&str, UserDenial> = ScopeResolution::Resolved("c_1");

    assert_eq!(authenticated.into_result().expect("a principal"), "u_1");
    assert_eq!(resolved.into_result().expect("a scope"), "c_1");
    assert!(Decision::<UserDenial>::Allow.into_result().is_ok());
}

#[test]
fn a_hook_that_denies_or_cannot_tell_lets_no_one_in() {
    let denied: Authentication<(), _> = Authentication::Denied(UserDenial::Banned);
    let hidden: ScopeResolution<(), _> = ScopeResolution::Denied(UserDenial::Banned);

    assert_eq!(status(denied.into_result()), Some(418));
    assert_eq!(
        status(Decision::Deny(UserDenial::Banned).into_result()),
        Some(418)
    );
    assert_eq!(status(hidden.into_result()), Some(418));

    let authentication: Authentication<(), UserDenial> = Authentication::Internal("down".into());
    let decision: Decision<UserDenial> = Decision::Internal("down".into());
    let resolution: ScopeResolution<(), UserDenial> = ScopeResolution::Internal("down".into());

    assert_eq!(status(authentication.into_result()), Some(500));
    assert_eq!(status(decision.into_result()), Some(500));
    assert_eq!(status(resolution.into_result()), Some(500));
}
