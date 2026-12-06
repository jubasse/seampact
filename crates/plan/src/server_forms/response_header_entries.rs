//! The response headers the boundary writes from a response's own IR headers
//! (`ResponseHeaderEntries.php`, ADR 0004 section 7): the deprecation, sunset and successor link
//! of a deprecated operation, and the `ETag` of an item versioned by `If-Match` (grammar
//! section 6).
//!
//! The other response headers are written from the members that derive them: the idempotency
//! replay, `cache.etag` and the paging headers.

use indexmap::IndexSet;
use seampact_ir::derivation_ids::CONCURRENCY_VERSION;
use seampact_ir::{
    ContractIr, Deprecation, Operation, Origin, Response, ResponseHeader, ResponseHeaderSemantic,
    ValueSourceIn, is_ir_calendar_date,
};
use seampact_target::{IrLocation, TargetFailure};

use crate::headers::header_dates::{deprecation_value, sunset_value};
use crate::refusal_code::{
    CONCURRENCY_ETAG_FIELD, IR_DEPRECATION_HEADERS, IR_DEPRECATION_SINCE, IR_DEPRECATION_SUCCESSOR,
};
use crate::server_forms::{Delivery, Refusals, ResponseHeaderEntry, ResponseHeaderValue};

/// The form of the refusal of a successor link to an operation of another api.
const SUCCESSOR_OTHER_API_FORM: &str = "deprecated.successor.otherApi";

/// The form of the refusal of an `ETag` no `If-Match` write of this api versions.
const ETAG_WITHOUT_WRITE_FORM: &str = "concurrency.etag.withoutWrite";

/// The headers that carry the deprecation of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeprecationSemantic {
    Deprecation,
    Sunset,
    SuccessorLink,
}

impl DeprecationSemantic {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Deprecation => "deprecation",
            Self::Sunset => "sunset",
            Self::SuccessorLink => "successorLink",
        }
    }

    fn of(semantic: Option<&ResponseHeaderSemantic>) -> Option<Self> {
        match semantic {
            Some(ResponseHeaderSemantic::Deprecation) => Some(Self::Deprecation),
            Some(ResponseHeaderSemantic::Sunset) => Some(Self::Sunset),
            Some(ResponseHeaderSemantic::SuccessorLink) => Some(Self::SuccessorLink),
            _ => None,
        }
    }
}

/// The reader of the response headers of an IR, which refuses by name a header it cannot write.
pub(super) struct ResponseHeaderEntries<'run> {
    ir: &'run ContractIr,
    refusals: &'run mut Refusals,
}

impl<'run> ResponseHeaderEntries<'run> {
    pub(super) fn new(ir: &'run ContractIr, refusals: &'run mut Refusals) -> Self {
        Self { ir, refusals }
    }

    /// The entries of one response, each a header the boundary writes, in the response's order;
    /// a header it cannot write is refused by name at `<at>/headers/<index>` and left out.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] when a deprecation date that passed the calendar-date check
    /// has no year, month and day.
    pub(super) fn of(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
    ) -> Result<Vec<ResponseHeaderEntry>, TargetFailure> {
        let mut entries = Vec::new();

        for (index, header) in response.headers.iter().enumerate() {
            let entry = self.entry(operation, header, &at.below_index("headers", index))?;

            entries.extend(entry);
        }

        Ok(entries)
    }

    // None for a header another member writes, or one refused here.
    fn entry(
        &mut self,
        operation: &Operation,
        header: &ResponseHeader,
        at: &IrLocation,
    ) -> Result<Option<ResponseHeaderEntry>, TargetFailure> {
        if let Some(semantic) = DeprecationSemantic::of(header.semantic.as_ref()) {
            return self.deprecation_entry(
                operation.deprecated.as_ref(),
                &header.name,
                semantic,
                at,
            );
        }

        let Some(derived_from) = header
            .derived_from
            .as_ref()
            .filter(|derived| derived.derivation == CONCURRENCY_VERSION)
        else {
            return Ok(None);
        };

        Ok(self.entity_tag_entry(operation, &header.name, derived_from.from.first(), at))
    }

    fn deprecation_entry(
        &mut self,
        deprecated: Option<&Deprecation>,
        name: &str,
        semantic: DeprecationSemantic,
        at: &IrLocation,
    ) -> Result<Option<ResponseHeaderEntry>, TargetFailure> {
        let Some(deprecated) = deprecated else {
            self.refusals.inconsistent(
                IR_DEPRECATION_HEADERS,
                &format!(
                    "A {} header on an operation that is not deprecated",
                    semantic.as_str()
                ),
                at,
            );

            return Ok(None);
        };

        if semantic == DeprecationSemantic::SuccessorLink {
            return Ok(self.successor_link_entry(deprecated, name, at));
        }

        let (date, value) = if semantic == DeprecationSemantic::Deprecation {
            (&deprecated.since, deprecation_value_of(&deprecated.since)?)
        } else {
            (&deprecated.sunset, sunset_value_of(&deprecated.sunset)?)
        };

        let Some(value) = value else {
            self.refusals.inconsistent(
                IR_DEPRECATION_SINCE,
                &format!(
                    "The {} header's date '{date}' is not a calendar date",
                    semantic.as_str()
                ),
                at,
            );

            return Ok(None);
        };

        Ok(Some(ResponseHeaderEntry {
            name: name.to_owned(),
            value: ResponseHeaderValue::Text(value),
        }))
    }

    fn successor_link_entry(
        &mut self,
        deprecated: &Deprecation,
        name: &str,
        at: &IrLocation,
    ) -> Option<ResponseHeaderEntry> {
        let (Some(successor), Some(rel)) = (&deprecated.successor, &deprecated.successor_rel)
        else {
            self.refusals.inconsistent(
                IR_DEPRECATION_HEADERS,
                "A successor link header on an operation without its successor and relation",
                at,
            );

            return None;
        };

        if successor.api != self.ir.api.id {
            self.refusals.waiting(
                SUCCESSOR_OTHER_API_FORM,
                &format!(
                    "The successor link to operation '{}' of api '{}'",
                    successor.id, successor.api
                ),
                at,
                Delivery::AfterOneZero,
            );

            return None;
        }

        let candidate = self
            .ir
            .operations
            .iter()
            .find(|candidate| candidate.id == successor.id);

        let Some(candidate) = candidate else {
            self.refusals.inconsistent(
                IR_DEPRECATION_SUCCESSOR,
                &format!(
                    "The successor '{}' is no operation of the api",
                    successor.id
                ),
                at,
            );

            return None;
        };

        Some(ResponseHeaderEntry {
            name: name.to_owned(),
            value: ResponseHeaderValue::SuccessorLink {
                path: candidate.path.clone(),
                rel: rel.clone(),
            },
        })
    }

    // The `ETag` of an item versioned by `If-Match`, from the item property the version is
    // compared with. A read of the resource has no `concurrency`: its ETag is derived from the
    // resource's, the origin its versioned writes name first, and they give the field.
    fn entity_tag_entry(
        &mut self,
        operation: &Operation,
        name: &str,
        resource_origin: Option<&Origin>,
        at: &IrLocation,
    ) -> Option<ResponseHeaderEntry> {
        if let Some(concurrency) = operation
            .concurrency
            .as_ref()
            .filter(|concurrency| concurrency.version.r#in == ValueSourceIn::Header)
        {
            return Some(entity_tag(name, &concurrency.field));
        }

        let fields: IndexSet<&str> = self
            .ir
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
            return Some(entity_tag(name, field));
        }

        if fields.len() > 1 {
            self.refusals.inconsistent(
                CONCURRENCY_ETAG_FIELD,
                "The If-Match writes of the resource this ETag is derived from compare different fields",
                at,
            );

            return None;
        }

        self.refusals.waiting(
            ETAG_WITHOUT_WRITE_FORM,
            "An ETag of a resource whose If-Match writes are not operations of this api",
            at,
            Delivery::AfterOneZero,
        );

        None
    }
}

fn entity_tag(name: &str, field: &str) -> ResponseHeaderEntry {
    ResponseHeaderEntry {
        name: name.to_owned(),
        value: ResponseHeaderValue::EntityTag {
            field: field.to_owned(),
        },
    }
}

fn is_same_origin(left: Option<&Origin>, right: Option<&Origin>) -> bool {
    matches!(
        (left, right),
        (Some(left_origin), Some(right_origin))
            if left_origin.layer == right_origin.layer
                && left_origin.pointer == right_origin.pointer
    )
}

// RFC 9745: `@` and the unix seconds of the day at 00:00:00 UTC; `None` for a text that is no
// calendar date.
fn deprecation_value_of(date: &str) -> Result<Option<String>, TargetFailure> {
    if !is_ir_calendar_date(date) {
        return Ok(None);
    }

    deprecation_value(date).map(Some)
}

// RFC 8594 and RFC 9110 section 5.6.7: the IMF-fixdate of the day at 00:00:00 GMT; `None` for no
// calendar date.
fn sunset_value_of(date: &str) -> Result<Option<String>, TargetFailure> {
    if !is_ir_calendar_date(date) {
        return Ok(None);
    }

    sunset_value(date).map(Some)
}

#[cfg(test)]
mod tests {
    use seampact_target::{Refusal, TargetId};
    use seampact_target_testing::{TestResult, json_at_mut, reference_ir_with};
    use serde_json::json;

    use super::*;

    const TARGET: TargetId = TargetId::new("test");
    const LEGACY_NOTE_INDEX: usize = 5;

    fn responses_ir() -> TestResult<ContractIr> {
        reference_ir_with("tasksResponses", |_| Ok(()))
    }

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
        let mut refusals = Refusals::new(TARGET);

        let entries = ResponseHeaderEntries::new(ir, &mut refusals).of(
            operation,
            response,
            &IrLocation::root().below(&["operations", "0", "responses", "0"]),
        )?;

        Ok((entries, refusals.into_refusals()))
    }

    fn text(name: &str, value: &str) -> ResponseHeaderEntry {
        ResponseHeaderEntry {
            name: name.to_owned(),
            value: ResponseHeaderValue::Text(value.to_owned()),
        }
    }

    #[test]
    fn a_deprecated_read_and_an_if_match_write_get_their_headers() -> TestResult {
        let ir = responses_ir()?;

        let (read, read_refusals) = entries_of(&ir, "legacyNote")?;
        let (write, write_refusals) = entries_of(&ir, "updateNote")?;

        assert_eq!(read_refusals, []);
        assert_eq!(write_refusals, []);
        assert_eq!(
            read,
            [
                entity_tag("ETag", "revision"),
                text("Deprecation", "@1798675200"),
                text("Sunset", "Wed, 30 Jun 2027 00:00:00 GMT"),
                ResponseHeaderEntry {
                    name: "Link".to_owned(),
                    value: ResponseHeaderValue::SuccessorLink {
                        path: "/responses/v1/notes/{noteId}".to_owned(),
                        rel: "successor-version".to_owned(),
                    },
                },
            ]
        );
        assert_eq!(write, [entity_tag("ETag", "revision")]);

        Ok(())
    }

    #[test]
    fn an_etag_no_if_match_write_versions_is_refused_by_name() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            let origin = format!(
                "/operations/{LEGACY_NOTE_INDEX}/responses/0/headers/0/derivedFrom/from/0/pointer"
            );

            *json_at_mut(document, &origin)? = json!("/surfaces/other/concurrency");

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
    fn a_successor_in_another_api_is_refused_by_name() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            *json_at_mut(
                document,
                &format!("/operations/{LEGACY_NOTE_INDEX}/deprecated/successor/api"),
            )? = json!("billing");

            Ok(())
        })?;

        let (_, refusals) = entries_of(&ir, "legacyNote")?;

        assert_eq!(refusals.len(), 1);
        assert_eq!(
            refusals[0].code,
            "deprecated.successor.otherApi.unsupported"
        );
        assert!(
            refusals[0]
                .message
                .starts_with("The successor link to operation '")
        );
        assert!(
            refusals[0]
                .message
                .contains("' of api 'billing' is not generated")
        );

        Ok(())
    }

    #[test]
    fn a_date_that_is_no_calendar_day_is_refused_with_the_date_at_its_header() -> TestResult {
        let ir = reference_ir_with("tasksResponses", |document| {
            *json_at_mut(
                document,
                &format!("/operations/{LEGACY_NOTE_INDEX}/deprecated/since"),
            )? = json!("2026-02-30");

            Ok(())
        })?;

        let (entries, refusals) = entries_of(&ir, "legacyNote")?;

        assert_eq!(entries.len(), 3);
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "ir.deprecation.since");
        assert_eq!(
            refusals[0].message,
            "The deprecation header's date '2026-02-30' is not a calendar date."
        );
        assert_eq!(
            refusals[0].member.as_deref(),
            Some("/operations/0/responses/0/headers/1")
        );

        Ok(())
    }

    #[test]
    fn a_missing_successor_or_a_deprecation_header_without_deprecation_is_refused() -> TestResult {
        let missing = reference_ir_with("tasksResponses", |document| {
            *json_at_mut(
                document,
                &format!("/operations/{LEGACY_NOTE_INDEX}/deprecated/successor/id"),
            )? = json!("nowhere");

            Ok(())
        })?;
        let not_deprecated = reference_ir_with("tasksResponses", |document| {
            document["operations"][LEGACY_NOTE_INDEX]
                .as_object_mut()
                .ok_or("the operation is no object")?
                .remove("deprecated");

            Ok(())
        })?;

        let (_, missing_refusals) = entries_of(&missing, "legacyNote")?;
        let (entries, not_deprecated_refusals) = entries_of(&not_deprecated, "legacyNote")?;

        assert_eq!(missing_refusals.len(), 1);
        assert_eq!(missing_refusals[0].code, "ir.deprecation.successor");
        assert_eq!(
            missing_refusals[0].message,
            "The successor 'nowhere' is no operation of the api."
        );
        assert_eq!(entries.len(), 1);
        assert_eq!(not_deprecated_refusals.len(), 3);
        assert!(
            not_deprecated_refusals
                .iter()
                .all(|refusal| refusal.code == "ir.deprecation.headers")
        );

        Ok(())
    }

    #[test]
    fn the_dates_are_written_from_their_fields_whatever_the_year() -> TestResult {
        assert_eq!(
            deprecation_value_of("2026-12-31")?.as_deref(),
            Some("@1798675200")
        );
        assert_eq!(
            sunset_value_of("0099-01-01")?.as_deref(),
            Some("Thu, 01 Jan 0099 00:00:00 GMT")
        );
        assert_eq!(sunset_value_of("2027-02-30")?, None);

        Ok(())
    }
}
