//! The case files of `packages/tools/http-suite/cases`, compiled into the binary.

use seampact_json::JsonValue;
use seampact_test_harness::HarnessError;

use crate::server_case::ServerCase;

macro_rules! case_file {
    ($id:literal) => {
        (
            $id,
            include_str!(concat!(
                "../../../packages/tools/http-suite/cases/",
                $id,
                ".json"
            )),
        )
    };
}

/// Every case file by id, in file name order.
const CASE_FILES: [(&str, &str); 129] = [
    case_file!("absolute-urls-from-public-origin"),
    case_file!("allow-listed-framework-route-boots"),
    case_file!("authenticate-hook-throws-answers-internal-error"),
    case_file!("bad-webhook-signature"),
    case_file!("batch-body-limit"),
    case_file!("batch-read-without-csrf-or-key"),
    case_file!("bearer-beside-cookie-skips-csrf"),
    case_file!("body-above-limit"),
    case_file!("cache-family-headers"),
    case_file!("caller-service-not-listed-forbidden"),
    case_file!("changes-since-feed-and-stale-token"),
    case_file!("channel-non-member-not-found"),
    case_file!("cookie-write-without-csrf-header"),
    case_file!("corrupt-gzip-body-answers-bad-request"),
    case_file!("deadline-missing-refused"),
    case_file!("deadline-passed-answers-timeout"),
    case_file!("decide-hook-throws-answers-internal-error"),
    case_file!("delete-answers-body"),
    case_file!("denied-requirement-short-circuits"),
    case_file!("deprecated-route-headers"),
    case_file!("derived-errors-default-codes"),
    case_file!("device-token-authenticates-device"),
    case_file!("empty-title-names-pointer-and-rule"),
    case_file!("etag-and-not-modified"),
    case_file!("every-cache-directive"),
    case_file!("every-operation-succeeds"),
    case_file!("filtered-out-operation-needs-no-handler"),
    case_file!("framework-route-check-off-boots"),
    case_file!("framework-route-check-off-keeps-hook-check"),
    case_file!("gzip-body-above-limit-once-inflated"),
    case_file!("gzip-body-of-several-members-is-read-whole"),
    case_file!("handler-declared-error-answered"),
    case_file!("handler-exception-answers-internal-error"),
    case_file!("head-runs-get-without-body"),
    case_file!("hook-check-off-boots"),
    case_file!("hook-check-off-keeps-framework-route-check"),
    case_file!("idempotency-key-in-progress"),
    case_file!("idempotency-key-missing"),
    case_file!("idempotency-key-reused"),
    case_file!("idempotent-replay-of-handler-error"),
    case_file!("idempotent-replay"),
    case_file!("if-match-precondition"),
    case_file!("input-rules"),
    case_file!("internal-token-authenticates-service"),
    case_file!("issues-reported-together"),
    case_file!("limit-above-max-clamped"),
    case_file!("limit-above-max-refused"),
    case_file!("malformed-json-answers-bad-request"),
    case_file!("member-action-version-conflict"),
    case_file!("missing-authenticate-hook-fails-boot"),
    case_file!("missing-decider-fails-boot"),
    case_file!("missing-handler-fails-boot"),
    case_file!("missing-scope-resolver-fails-boot"),
    case_file!("mount-mismatch-fails-boot"),
    case_file!("mount-mismatch-refused-at-first-request"),
    case_file!("not-found-doubled-slash"),
    case_file!("not-found-percent-encoded-segment"),
    case_file!("not-found-trailing-slash"),
    case_file!("not-found-unknown-sub-path"),
    case_file!("opaque-null-refused-when-not-nullable"),
    case_file!("optional-auth-refused-credential"),
    case_file!("outside-base-path-is-app-not-found"),
    case_file!("overridden-right-reaches-its-own-hook"),
    case_file!("pack-api-platform-error-code"),
    case_file!("pack-api-platform-item-iri"),
    case_file!("pack-api-platform-media-types"),
    case_file!("pack-api-platform-page-next-link"),
    case_file!("pack-api-platform-validation-violations"),
    case_file!("pack-hal-error-code"),
    case_file!("pack-hal-media-types"),
    case_file!("pack-hal-page-next-link"),
    case_file!("pack-jsonapi-error-code"),
    case_file!("pack-jsonapi-media-types"),
    case_file!("pack-jsonapi-page-next-link"),
    case_file!("pack-laravel-empty-list-last-is-first"),
    case_file!("pack-laravel-error-code"),
    case_file!("pack-laravel-media-types"),
    case_file!("pack-laravel-page-next-link"),
    case_file!("pack-spring-empty-list-counts-no-page"),
    case_file!("pack-spring-page-by-number"),
    case_file!("page-links-next-page"),
    case_file!("pattern-allow-listed-framework-route-boots"),
    case_file!("plus-json-media-type-unsupported"),
    case_file!("query-list-bad-item-refused"),
    case_file!("query-list-repeat-filters"),
    case_file!("query-number-decoding"),
    case_file!("recent-auth-denied"),
    case_file!("recent-auth-proof-required"),
    case_file!("refusal-before-handler-not-stored"),
    case_file!("relay-sends-restricted-fields"),
    case_file!("requirements-run-in-declared-order"),
    case_file!("restricted-input-field-accepted-with-right"),
    case_file!("restricted-input-field-kept-with-right"),
    case_file!("restricted-input-field-refused-without-right"),
    case_file!("restricted-input-field-stripped-without-right"),
    case_file!("restricted-output-field-absent-from-lists-without-right"),
    case_file!("restricted-output-field-absent-in-nested-array"),
    case_file!("restricted-output-field-absent-without-right"),
    case_file!("restricted-output-field-present-in-lists-with-right"),
    case_file!("restricted-output-field-present-with-right"),
    case_file!("right-denied-answers-forbidden"),
    case_file!("scope-non-member-denied"),
    case_file!("scope-resolver-throws-answers-internal-error"),
    case_file!("sensitive-field-never-logged"),
    case_file!("sensitive-field-no-store"),
    case_file!("service-write-without-actor-surface"),
    case_file!("several-success-statuses"),
    case_file!("signed-webhook-without-csrf-or-key"),
    case_file!("split-sort-github-pages"),
    case_file!("stale-body-version-conflict"),
    case_file!("stale-delete-version-conflict"),
    case_file!("stale-webhook-signature"),
    case_file!("stripe-list-more-and-exclusive-cursors"),
    case_file!("throttle-bucket-reaches-decide-hook"),
    case_file!("throttled-with-retry-after"),
    case_file!("trace-context-relayed-to-handler"),
    case_file!("unauthenticated-without-credentials"),
    case_file!("undeclared-handler-error-answers-internal-error"),
    case_file!("undeclared-member-stripped-from-page-items"),
    case_file!("undeclared-member-stripped"),
    case_file!("undeclared-query-key-on-health"),
    case_file!("undeclared-sort-key-on-list-tasks"),
    case_file!("undeclared-status-answers-internal-error"),
    case_file!("unknown-body-key-refused"),
    case_file!("unknown-content-encoding-unsupported"),
    case_file!("unknown-enum-value-refused"),
    case_file!("unlisted-framework-route-fails-boot"),
    case_file!("wrong-method-on-tasks-path"),
    case_file!("wrong-method-on-tasks-service-path"),
];

/// Every shipped case, so a run needs no file on disk.
///
/// # Errors
///
/// A case file is not JSON or breaks the case format.
pub fn shipped_cases() -> Result<Vec<ServerCase>, HarnessError> {
    CASE_FILES
        .iter()
        .map(|(id, text)| {
            let file = format!("{id}.json");
            let value: JsonValue =
                serde_json::from_str(text).map_err(|cause| HarnessError::NotJson {
                    path: file.clone().into(),
                    cause,
                })?;

            ServerCase::read(&value, &file)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn every_case_file_of_the_folder_is_embedded_under_its_id() {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../packages/tools/http-suite/cases"
        );
        let mut on_disk: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        on_disk.sort();

        let embedded: Vec<String> = shipped_cases()
            .unwrap()
            .iter()
            .map(|case| format!("{}.json", case.header.id))
            .collect();

        assert_eq!(embedded, on_disk);
    }
}
