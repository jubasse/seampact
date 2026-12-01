//! The route table entries of an operation's input, version header and idempotency.

use seampact_ir::{Idempotency, IdempotencyEnforcement, Operation, ValueSourceIn};
use seampact_plan::{JSON_MEDIA_TYPE, headers::fingerprint_header_names};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_inconsistent_ir, refuse_not_generated_yet,
    refuse_unknown_value_at,
};

use crate::refusal_code;
use crate::route_table_source::SourceValue;

const IF_MATCH_HEADER: &str = "if-match";

/// The entry of the request body of `operation`; a body that is not JSON is pushed on `refusals`.
pub fn input_entry(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let Some(input) = &operation.input else {
        return SourceValue::Undefined;
    };
    let media = input.media.as_str();

    if media != JSON_MEDIA_TYPE {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::InputMedia,
            &format!("A '{media}' request body"),
            &location.below(&["input", "media"]),
        ));
    }

    SourceValue::object([
        ("media", SourceValue::text(media)),
        ("limitBytes", SourceValue::integer(input.body_limit_bytes)),
        ("rawBody", SourceValue::Boolean(input.raw_body)),
    ])
}

// Where the operation's version is read from.
enum VersionHeader {
    // Not a header, or no version.
    NotRead,
    // A header whose name the IR does not write.
    Unnamed,
    // The header, lower case.
    Named(String),
}

fn version_header_of(operation: &Operation) -> VersionHeader {
    let Some(concurrency) = &operation.concurrency else {
        return VersionHeader::NotRead;
    };
    let version = &concurrency.version;

    if version.r#in != ValueSourceIn::Header {
        return VersionHeader::NotRead;
    }

    version
        .name
        .as_deref()
        .map_or(VersionHeader::Unnamed, |name| {
            VersionHeader::Named(name.to_lowercase())
        })
}

/// What the generated handler does to compare the version, for the warning of a form the boundary
/// leaves to the handler.
#[must_use]
pub fn concurrency_fix(operation: &Operation) -> &'static str {
    match version_header_of(operation) {
        VersionHeader::NotRead => {
            "Compare the version in the input with the stored one and answer the stateConflict code when they differ."
        }
        VersionHeader::Named(name) if name == IF_MATCH_HEADER => {
            "Compare the If-Match version in the input (unquoted, `7` for `\"7\"` or `W/\"7\"`) with the stored one and answer the preconditionFailed code when they differ; keep the stored version an integer or visible ASCII text without `\"`, which the item's ETag can carry."
        }
        VersionHeader::Named(_) | VersionHeader::Unnamed => {
            "Compare the version header in the input with the stored one and answer the preconditionFailed code when they differ."
        }
    }
}

/// The entry of the version header of `operation`; a header version without its name is pushed on
/// `refusals`.
pub fn version_header_entry(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let name = match version_header_of(operation) {
        VersionHeader::NotRead => return SourceValue::Undefined,
        VersionHeader::Named(name) => name,
        VersionHeader::Unnamed => {
            refusals.push(refuse_inconsistent_ir(
                refusal_code::IR_CONCURRENCY_VERSION_NAME,
                "A header version without its header name",
                &location.below(&["concurrency", "version"]),
            ));

            return SourceValue::Undefined;
        }
    };
    let is_entity_tag = name == IF_MATCH_HEADER;

    SourceValue::object([
        ("name", SourceValue::text(name)),
        ("entityTag", SourceValue::Boolean(is_entity_tag)),
    ])
}

/// The entry of the idempotency key of `operation`; a form the boundary does not enforce is
/// pushed on `refusals`.
pub fn idempotency_entry(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let derived = match &operation.idempotency {
        None | Some(Idempotency::Exempt(_)) => return SourceValue::Undefined,
        Some(Idempotency::Unknown(unknown)) => {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["idempotency", "kind"]),
                unknown.tag(),
            ));

            return SourceValue::Undefined;
        }
        Some(Idempotency::Derived(derived)) => derived,
    };

    if derived.enforce != IdempotencyEnforcement::Boundary {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::IdempotencyEnforce,
            &format!("Idempotency enforced by '{}'", derived.enforce.as_str()),
            &location.below(&["idempotency"]),
        ));
    }

    let fingerprint_headers = fingerprint_header_names(&operation.params.header)
        .into_iter()
        .map(SourceValue::Text)
        .collect();

    SourceValue::object([
        ("header", SourceValue::text(&derived.header)),
        ("replayHeader", SourceValue::text(&derived.replay_header)),
        ("lifetimeMs", SourceValue::integer(derived.lifetime_ms)),
        ("fingerprintHeaders", SourceValue::List(fingerprint_headers)),
    ])
}
