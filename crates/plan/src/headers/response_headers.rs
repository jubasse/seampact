//! The response headers a server writes from a response's own IR headers (ADR 0004 section 7).
//!
//! The deprecation, sunset and successor link of a deprecated operation, and the `ETag` of an
//! item versioned by `If-Match` (grammar section 6). The other response headers are written from
//! the members that derive them: the idempotency replay, `cache.etag` and the paging headers.

use indexmap::IndexSet;
use seampact_ir::derivation_ids::CONCURRENCY_VERSION;
use seampact_ir::{
    ContractIr, Deprecation, Operation, Origin, Response, ResponseHeader, ResponseHeaderSemantic,
    ValueSourceIn, is_ir_calendar_date,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_inconsistent_ir,
    refuse_not_generated_yet,
};

use super::header_dates::{deprecation_value, sunset_value};
use crate::refusal_code;

/// One response header the boundary writes from the route table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResponseHeaderEntry {
    /// A fixed text: the `Deprecation` (RFC 9745) or `Sunset` (RFC 8594) date.
    Text {
        /// The header's name.
        name: String,
        /// Its value.
        value: String,
    },
    /// The `Link` to the successor of a deprecated operation.
    SuccessorLink {
        /// The header's name.
        name: String,
        /// The successor's path, prefixed with the mount.
        path: String,
        /// The link relation.
        rel: String,
    },
    /// The `ETag` of an item versioned by `If-Match`.
    EntityTag {
        /// The header's name.
        name: String,
        /// The item property the version is compared with.
        field: String,
    },
}

/// The headers of `response` the boundary writes from the route table, in the response's order;
/// a header another member of the table writes is left out.
///
/// A header the server cannot write is pushed on `refusals` at
/// `<location>/headers/<index>` and left out.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a deprecation date that passed the calendar-date check has
/// no year, month and day.
pub fn response_header_entries(
    ir: &ContractIr,
    operation: &Operation,
    response: &Response,
    location: &IrLocation,
    mount: &str,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<ResponseHeaderEntry>, TargetFailure> {
    let mut entries: Vec<ResponseHeaderEntry> = Vec::new();

    for (index, header) in response.headers.iter().enumerate() {
        let header_location = location.below_index("headers", index);

        match header_entry(ir, operation, header, &header_location, mount)? {
            None => {}
            Some(HeaderOutcome::Refused(refusal)) => refusals.push(refusal),
            Some(HeaderOutcome::Entry(entry)) => entries.push(entry),
        }
    }

    Ok(entries)
}

/// What a response header becomes: an entry of the route table, or the refusal of a header the
/// server cannot write.
enum HeaderOutcome {
    Entry(ResponseHeaderEntry),
    Refused(Refusal),
}

/// The headers that carry the deprecation of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeprecationSemantic {
    Deprecation,
    Sunset,
    SuccessorLink,
}

impl DeprecationSemantic {
    fn as_str(self) -> &'static str {
        match self {
            Self::Deprecation => "deprecation",
            Self::Sunset => "sunset",
            Self::SuccessorLink => "successorLink",
        }
    }
}

fn is_deprecation_semantic(
    semantic: Option<&ResponseHeaderSemantic>,
) -> Option<DeprecationSemantic> {
    match semantic {
        Some(ResponseHeaderSemantic::Deprecation) => Some(DeprecationSemantic::Deprecation),
        Some(ResponseHeaderSemantic::Sunset) => Some(DeprecationSemantic::Sunset),
        Some(ResponseHeaderSemantic::SuccessorLink) => Some(DeprecationSemantic::SuccessorLink),
        _ => None,
    }
}

fn header_entry(
    ir: &ContractIr,
    operation: &Operation,
    header: &ResponseHeader,
    location: &IrLocation,
    mount: &str,
) -> Result<Option<HeaderOutcome>, TargetFailure> {
    if let Some(semantic) = is_deprecation_semantic(header.semantic.as_ref()) {
        return deprecation_entry(ir, operation, &header.name, semantic, mount, location).map(Some);
    }

    let Some(derived_from) = header
        .derived_from
        .as_ref()
        .filter(|derived| derived.derivation == CONCURRENCY_VERSION)
    else {
        return Ok(None);
    };

    Ok(Some(entity_tag_entry(
        ir,
        operation,
        &header.name,
        derived_from.from.first(),
        location,
    )))
}

// The IR types `since` and `sunset` as required, so the TypeScript's check of a missing date has
// no Rust form: a document without one does not decode.
fn deprecation_entry(
    ir: &ContractIr,
    operation: &Operation,
    name: &str,
    semantic: DeprecationSemantic,
    mount: &str,
    location: &IrLocation,
) -> Result<HeaderOutcome, TargetFailure> {
    let Some(deprecated) = &operation.deprecated else {
        return Ok(HeaderOutcome::Refused(refuse_inconsistent_ir(
            refusal_code::IR_DEPRECATION_HEADERS,
            &format!(
                "A {} header on an operation that is not deprecated",
                semantic.as_str()
            ),
            location,
        )));
    };

    if semantic == DeprecationSemantic::SuccessorLink {
        return Ok(successor_link_entry(ir, deprecated, name, mount, location));
    }

    let date = if semantic == DeprecationSemantic::Deprecation {
        &deprecated.since
    } else {
        &deprecated.sunset
    };

    if !is_ir_calendar_date(date) {
        return Ok(HeaderOutcome::Refused(refuse_inconsistent_ir(
            refusal_code::IR_DEPRECATION_SINCE,
            &format!(
                "The {} header's date is not a calendar date",
                semantic.as_str()
            ),
            location,
        )));
    }

    let value = if semantic == DeprecationSemantic::Deprecation {
        deprecation_value(date)?
    } else {
        sunset_value(date)?
    };

    Ok(HeaderOutcome::Entry(ResponseHeaderEntry::Text {
        name: name.to_owned(),
        value,
    }))
}

fn successor_link_entry(
    ir: &ContractIr,
    deprecated: &Deprecation,
    name: &str,
    mount: &str,
    location: &IrLocation,
) -> HeaderOutcome {
    let (Some(successor), Some(rel)) = (&deprecated.successor, &deprecated.successor_rel) else {
        return HeaderOutcome::Refused(refuse_inconsistent_ir(
            refusal_code::IR_DEPRECATION_HEADERS,
            "A successor link header on an operation without its successor and relation",
            location,
        ));
    };

    if successor.api != ir.api.id {
        return HeaderOutcome::Refused(refuse_not_generated_yet(
            NotGeneratedForm::DeprecatedSuccessorOtherApi,
            &format!(
                "The successor link to operation '{}' of api '{}'",
                successor.id, successor.api
            ),
            location,
        ));
    }

    let Some(successor_operation) = ir
        .operations
        .iter()
        .find(|candidate| candidate.id == successor.id)
    else {
        return HeaderOutcome::Refused(refuse_inconsistent_ir(
            refusal_code::IR_DEPRECATION_SUCCESSOR,
            &format!(
                "The successor '{}' is no operation of the api",
                successor.id
            ),
            location,
        ));
    };

    HeaderOutcome::Entry(ResponseHeaderEntry::SuccessorLink {
        name: name.to_owned(),
        path: format!("{mount}{}", successor_operation.path),
        rel: rel.clone(),
    })
}

fn entity_tag_entry(
    ir: &ContractIr,
    operation: &Operation,
    name: &str,
    resource_origin: Option<&Origin>,
    location: &IrLocation,
) -> HeaderOutcome {
    if let Some(concurrency) = operation
        .concurrency
        .as_ref()
        .filter(|concurrency| concurrency.version.r#in == ValueSourceIn::Header)
    {
        return HeaderOutcome::Entry(ResponseHeaderEntry::EntityTag {
            name: name.to_owned(),
            field: concurrency.field.clone(),
        });
    }

    let fields: IndexSet<&str> = ir
        .operations
        .iter()
        .filter_map(|candidate| candidate.concurrency.as_ref())
        .filter(|concurrency| {
            concurrency.version.r#in == ValueSourceIn::Header
                && is_same_origin(concurrency.derived_from.from.first(), resource_origin)
        })
        .map(|concurrency| concurrency.field.as_str())
        .collect();

    if let (Some(field), 1) = (fields.first(), fields.len()) {
        return HeaderOutcome::Entry(ResponseHeaderEntry::EntityTag {
            name: name.to_owned(),
            field: (*field).to_owned(),
        });
    }

    if fields.len() > 1 {
        return HeaderOutcome::Refused(refuse_inconsistent_ir(
            refusal_code::CONCURRENCY_ETAG_FIELD,
            "The If-Match writes of the resource this ETag is derived from compare different fields",
            location,
        ));
    }

    HeaderOutcome::Refused(refuse_not_generated_yet(
        NotGeneratedForm::ConcurrencyEtagWithoutWrite,
        "An ETag of a resource whose If-Match writes are not operations of this api",
        location,
    ))
}

fn is_same_origin(left: Option<&Origin>, right: Option<&Origin>) -> bool {
    matches!(
        (left, right),
        (Some(left_origin), Some(right_origin))
            if left_origin.layer == right_origin.layer
                && left_origin.pointer == right_origin.pointer
    )
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
    use serde_json::json;

    use super::*;

    const MOUNT: &str = "/api";

    fn operation_named<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<&'ir Operation> {
        ir.operations
            .iter()
            .find(|operation| operation.id.as_str() == id)
            .ok_or_else(|| format!("the IR has no operation {id}").into())
    }

    fn entries_of(
        ir: &ContractIr,
        operation_id: &str,
    ) -> TestResult<(Vec<ResponseHeaderEntry>, Vec<Refusal>)> {
        let operation = operation_named(ir, operation_id)?;
        let response = operation.responses.first().ok_or("no response")?;
        let mut refusals = Vec::new();

        let entries = response_header_entries(
            ir,
            operation,
            response,
            &IrLocation::root().below(&["operations", "0", "responses", "0"]),
            MOUNT,
            &mut refusals,
        )?;

        Ok((entries, refusals))
    }

    fn responses_ir() -> TestResult<ContractIr> {
        reference_ir_with("tasksResponses", |_| Ok(()))
    }

    #[test]
    fn a_deprecated_operation_writes_its_etag_dates_and_successor_link_in_the_response_order()
    -> TestResult {
        let (entries, refusals) = entries_of(&responses_ir()?, "legacyNote")?;

        assert_eq!(refusals, []);
        assert_eq!(
            entries,
            [
                ResponseHeaderEntry::EntityTag {
                    name: "ETag".to_owned(),
                    field: "revision".to_owned(),
                },
                ResponseHeaderEntry::Text {
                    name: "Deprecation".to_owned(),
                    value: "@1798675200".to_owned(),
                },
                ResponseHeaderEntry::Text {
                    name: "Sunset".to_owned(),
                    value: "Wed, 30 Jun 2027 00:00:00 GMT".to_owned(),
                },
                ResponseHeaderEntry::SuccessorLink {
                    name: "Link".to_owned(),
                    path: "/api/responses/v1/notes/{noteId}".to_owned(),
                    rel: "successor-version".to_owned(),
                },
            ]
        );

        Ok(())
    }

    #[test]
    fn a_response_without_deprecation_or_etag_headers_has_no_entry() -> TestResult {
        let (entries, refusals) = entries_of(&responses_ir()?, "updateNote")?;

        assert_eq!(refusals, []);
        assert_eq!(
            entries,
            [ResponseHeaderEntry::EntityTag {
                name: "ETag".to_owned(),
                field: "revision".to_owned(),
            }]
        );

        Ok(())
    }

    #[test]
    fn a_date_that_is_no_calendar_day_is_refused_at_its_header_and_left_out() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            *json_at_mut(document, "/operations/5/deprecated/since")? = json!("2026-02-30");

            Ok(())
        })?;

        let (entries, refusals) = entries_of(&ir, "legacyNote")?;

        assert_eq!(entries.len(), 3);
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "ir.deprecation.since");
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/operations/0/responses/0/headers/1")
        );

        Ok(())
    }

    #[test]
    fn a_successor_of_another_api_or_a_missing_operation_is_refused() -> TestResult {
        let other_api = reference_ir_with("tasksResponses", |document| {
            *json_at_mut(document, "/operations/5/deprecated/successor/api")? = json!("elsewhere");

            Ok(())
        })?;
        let missing = reference_ir_with("tasksResponses", |document| {
            *json_at_mut(document, "/operations/5/deprecated/successor/id")? = json!("nowhere");

            Ok(())
        })?;

        let (_, other_api_refusals) = entries_of(&other_api, "legacyNote")?;
        let (_, missing_refusals) = entries_of(&missing, "legacyNote")?;

        assert_eq!(other_api_refusals.len(), 1);
        assert_eq!(
            other_api_refusals[0].code,
            "deprecated.successor.otherApi.unsupported"
        );
        assert_eq!(missing_refusals.len(), 1);
        assert_eq!(missing_refusals[0].code, "ir.deprecation.successor");

        Ok(())
    }

    #[test]
    fn a_deprecation_header_on_an_operation_that_is_not_deprecated_is_refused() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            document["operations"][5]
                .as_object_mut()
                .ok_or("operation 5 is no object")?
                .remove("deprecated");

            Ok(())
        })?;

        let (entries, refusals) = entries_of(&ir, "legacyNote")?;

        assert_eq!(entries.len(), 1);
        assert_eq!(refusals.len(), 3);
        assert!(
            refusals
                .iter()
                .all(|refusal| refusal.code == "ir.deprecation.headers")
        );
        assert!(
            refusals[0]
                .message
                .starts_with("A deprecation header on an operation that is not deprecated")
        );

        Ok(())
    }

    #[test]
    fn an_etag_whose_if_match_writes_compare_different_fields_is_refused() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            let operations = seampact_target_testing::json_items_at_mut(document, "/operations")?;
            let mut other_write = operations[7].clone();

            other_write["id"] = json!("replaceNote");
            other_write["concurrency"]["field"] = json!("etag");
            operations.push(other_write);

            Ok(())
        })?;

        let (entries, refusals) = entries_of(&ir, "legacyNote")?;

        assert_eq!(entries.len(), 3);
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "concurrency.etag.field");

        Ok(())
    }

    #[test]
    fn an_etag_of_a_resource_with_no_if_match_write_is_refused_by_name() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            document["operations"][7]["concurrency"]["version"]["in"] = json!("query");

            Ok(())
        })?;

        let (entries, refusals) = entries_of(&ir, "legacyNote")?;

        assert_eq!(entries.len(), 3);
        assert_eq!(refusals.len(), 1);
        assert_eq!(
            refusals[0].code,
            "concurrency.etag.withoutWrite.unsupported"
        );

        Ok(())
    }

    #[test]
    fn only_a_layer_and_pointer_both_equal_make_two_origins_the_same() {
        let origin = |layer: &str, pointer: &str| -> Origin {
            serde_json::from_value(json!({ "layer": layer, "pointer": pointer })).unwrap()
        };

        assert!(is_same_origin(
            Some(&origin("api", "/a")),
            Some(&origin("api", "/a"))
        ));
        assert!(!is_same_origin(
            Some(&origin("api", "/a")),
            Some(&origin("shared", "/a"))
        ));
        assert!(!is_same_origin(
            Some(&origin("api", "/a")),
            Some(&origin("api", "/b"))
        ));
        assert!(!is_same_origin(None, None));
        assert!(!is_same_origin(Some(&origin("api", "/a")), None));
    }
}
