//! The boot runner against a shell double of the sample app.

#![cfg(unix)]
#![allow(clippy::unwrap_used, reason = "test helpers unwrap their own inputs")]

use std::collections::BTreeMap;
use std::time::Duration;

use camino::Utf8Path;
use seampact_json::JsonValue;
use seampact_test_harness::{CaseOutcome, SuiteReport};
use seampact_test_server::{AppCommand, BootRun, ServerCase, ServerSuiteError, run_boot_suite};

/// The allow-listed variant starts, `missing-handler` never ends, `missing-scope-resolver` refuses
/// with its message wrapped as a console wraps it, every other variant refuses.
const SAMPLE_APP: &str = r#"
case "$SEAMPACT_SUITE_BOOT_VARIANT" in
  allow-listed-framework-route) echo 'seampact-suite: started' ;;
  missing-handler) exec sleep 60 ;;
  missing-scope-resolver)
    printf "  seampact: the api 'tasks' cannot\n  start: no scope resolver for the scope 'chan  \n  nel'  \n" >&2
    exit 1 ;;
  *) echo "seampact: the api 'tasks' cannot start: no decider for 'roles'" >&2; exit 1 ;;
esac
"#;

/// A started shell gets room on a busy machine; only the hanging app needs a short wait.
const START_TIMEOUT: Duration = Duration::from_secs(20);
const HANG_TIMEOUT: Duration = Duration::from_millis(500);

fn case(id: &str, members: &str) -> ServerCase {
    let text = format!(r#"{{"id":"{id}","title":"A case","checks":["CHK-062"],{members}}}"#);
    let value: JsonValue = serde_json::from_str(&text).unwrap();

    ServerCase::read(&value, id).unwrap()
}

fn boot_case(id: &str, boot: &str) -> ServerCase {
    case(id, &format!(r#""profiles":["boot"],"boot":{boot}"#))
}

fn run(
    script: &str,
    refusals: &BTreeMap<String, String>,
    start_timeout: Duration,
    cases: &[ServerCase],
) -> Result<SuiteReport, ServerSuiteError> {
    let arguments = ["-c".to_owned(), script.to_owned()];

    run_boot_suite(
        &BootRun {
            target: "stub",
            app: AppCommand {
                program: "sh",
                arguments: &arguments,
                working_directory: Utf8Path::new("."),
                start_timeout,
            },
            refusals,
        },
        cases,
    )
}

fn failures_of(cases: &[ServerCase], start_timeout: Duration) -> Vec<Vec<String>> {
    run(SAMPLE_APP, &BTreeMap::new(), start_timeout, cases)
        .unwrap()
        .cases()
        .iter()
        .map(|result| result.failures().to_vec())
        .collect()
}

#[test]
fn a_refusal_with_its_diagnostic_and_a_start_pass_and_a_refused_case_starts_nothing() {
    let cases = [
        boot_case(
            "refused",
            r#"{"variant":"missing-decider","outcome":"refuses","diagnostic":["cannot start","no decider for 'roles'"]}"#,
        ),
        boot_case(
            "started",
            r#"{"variant":"allow-listed-framework-route","outcome":"starts"}"#,
        ),
        boot_case(
            "not-run",
            r#"{"variant":"missing-handler","outcome":"refuses","diagnostic":["x"]}"#,
        ),
    ];
    let refusals = BTreeMap::from([("not-run".to_owned(), "no check yet".to_owned())]);

    let report = run(SAMPLE_APP, &refusals, START_TIMEOUT, &cases).unwrap();

    assert_eq!(report.count(CaseOutcome::Passed), 2);
    assert_eq!(report.count(CaseOutcome::Failed), 0);
    assert_eq!(report.count(CaseOutcome::Refused), 1);
}

#[test]
fn a_missing_diagnostic_a_refused_start_and_a_started_refusal_fail() {
    let cases = [
        boot_case(
            "wrong-diagnostic",
            r#"{"variant":"missing-decider","outcome":"refuses","diagnostic":["no scope resolver"]}"#,
        ),
        boot_case(
            "refuses-instead",
            r#"{"variant":"missing-decider","outcome":"starts"}"#,
        ),
        boot_case(
            "starts-instead",
            r#"{"variant":"allow-listed-framework-route","outcome":"refuses","diagnostic":["x"]}"#,
        ),
    ];

    let failures = failures_of(&cases, START_TIMEOUT);

    let expected = [
        r#"the 'missing-decider' app refused without "no scope resolver"; output: "seampact"#,
        r#"the 'missing-decider' app did not start (exit 1); output: "seampact"#,
        r#"the 'allow-listed-framework-route' app started, expected a refusal; output: "seampact-suite: started\n""#,
    ];

    for (found, expected) in failures.iter().zip(expected) {
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with(expected), "{found:?}");
    }
}

#[test]
fn a_diagnostic_matches_whatever_white_space_the_console_wraps_it_with() {
    let cases = [boot_case(
        "wrapped",
        r#"{"variant":"missing-scope-resolver","outcome":"refuses","diagnostic":["the api 'tasks' cannot start","no scope resolver for the scope 'channel'"]}"#,
    )];

    assert_eq!(failures_of(&cases, START_TIMEOUT), [Vec::<String>::new()]);
}

#[test]
fn an_app_that_neither_starts_nor_exits_is_stopped() {
    let cases = [boot_case(
        "hangs",
        r#"{"variant":"missing-handler","outcome":"refuses","diagnostic":["x"]}"#,
    )];

    assert_eq!(
        failures_of(&cases, HANG_TIMEOUT),
        [[r#"the 'missing-handler' app neither started nor exited in time; output: """#]]
    );
}

#[test]
fn a_case_of_another_profile_and_a_command_that_cannot_run_stop_the_run() {
    let http = case(
        "http",
        r#""profiles":["default"],"steps":[{"request":{"method":"GET","path":"/"},"expect":{"status":200}}]"#,
    );
    let foreign = run(SAMPLE_APP, &BTreeMap::new(), START_TIMEOUT, &[http]);

    assert!(
        matches!(foreign, Err(ServerSuiteError::ForeignCases { .. })),
        "{foreign:?}"
    );

    let refusals = BTreeMap::new();
    let run = BootRun {
        target: "stub",
        app: AppCommand {
            program: "seampact-no-such-app",
            arguments: &[],
            working_directory: Utf8Path::new("."),
            start_timeout: START_TIMEOUT,
        },
        refusals: &refusals,
    };
    let started = boot_case(
        "started",
        r#"{"variant":"allow-listed-framework-route","outcome":"starts"}"#,
    );
    let not_run = run_boot_suite(&run, &[started]);

    assert!(
        matches!(not_run, Err(ServerSuiteError::AppNotRun { .. })),
        "{not_run:?}"
    );
}
