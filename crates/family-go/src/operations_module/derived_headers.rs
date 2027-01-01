//! The headers a success sends beside those its handler answers: the entity tag of a versioned item, and those of a
//! deprecated operation.

use seampact_ir::{ContractIr, Operation, Response, ResponseShape, TypeUse};
use seampact_json::pointer_below;
use seampact_plan::headers::{ResponseHeaderEntry, response_header_entries};
use seampact_plan::refusal_code::CONCURRENCY_ETAG_FIELD;
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use super::OperationsModule;
use super::restricted_replies::rights_of_response;
use super::results::RESPONSE;
use crate::go_literal::string_literal;
use crate::go_writer::GoWriter;
use crate::operation_names::BODY_FIELD;

/// The exchange the method of a success reads the path of the request from.
const EXCHANGE: &str = "x";

/// The headers the boundary writes on `response` by itself. One it cannot write is refused, once however often it is
/// asked.
pub(crate) fn derived_headers(
    ir: &ContractIr,
    operation: &Operation,
    response: &Response,
    at: &IrLocation,
    mount: &str,
    refusals: &mut Refusals,
) -> Result<Vec<ResponseHeaderEntry>, TargetFailure> {
    let mut unwritten = Vec::new();
    let headers = response_header_entries(ir, operation, response, at, mount, &mut unwritten)?;

    refusals.add_at_free_places(unwritten);

    Ok(headers)
}

/// Whether the successes of `operation` link to its successor, whose path takes the parameters of the request: their
/// method then reads the exchange.
pub(crate) fn links_to_successor(operation: &Operation) -> bool {
    operation
        .deprecated
        .as_ref()
        .is_some_and(|deprecated| deprecated.successor.is_some())
}

impl OperationsModule<'_, '_> {
    /// Writes the statements that add the derived headers of `response` to `header`. They follow those of its handler's
    /// headers, and add rather than set: a `Link` the handler answers stays.
    pub(super) fn write_derived_headers(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
        written: &mut GoWriter,
    ) -> Result<(), TargetFailure> {
        let headers = derived_headers(self.ir, operation, response, at, self.mount, self.refusals)?;

        for header in headers {
            match header {
                ResponseHeaderEntry::Text { name, value } => {
                    write_added(&name, &string_literal(&value), written);
                }
                ResponseHeaderEntry::SuccessorLink { name, path, rel } => {
                    let link = format!(
                        "{EXCHANGE}.SuccessorLink({}, {})",
                        string_literal(&path),
                        string_literal(&rel)
                    );

                    write_computed(&name, "link", &link, written);
                }
                ResponseHeaderEntry::EntityTag { name, field } => {
                    let Some(member) = self.item_field(response, &field) else {
                        self.refusals.inconsistent(
                            CONCURRENCY_ETAG_FIELD,
                            &format!(
                                "The body of the response has no property '{field}' to write its ETag from"
                            ),
                            &at.below(&["body"]),
                        );

                        continue;
                    };

                    if rights_of_response(operation, response)
                        .any(|field_right| field_right.pointer == pointer_below("", &[&field]))
                    {
                        self.refusals.waiting(
                            "fieldRight.entityTag",
                            &format!("An ETag written from '{field}', a member that asks a right"),
                            &at.below(&["body"]),
                            Delivery::Consumer,
                        );

                        continue;
                    }

                    let tag = format!(
                        "seampact.VersionETag({}, {RESPONSE}.{BODY_FIELD}.{member})",
                        string_literal(&field)
                    );

                    write_computed(&name, "tag", &tag, written);
                }
            }
        }

        Ok(())
    }

    /// The Go field of the member `property` of the item `response` answers.
    fn item_field(&self, response: &Response, property: &str) -> Option<&str> {
        let (ResponseShape::Item, Some(TypeUse::Ref(item))) = (&response.shape, &response.body)
        else {
            return None;
        };

        self.names
            .fields
            .get(item.schema.as_str())?
            .get(property)
            .map(String::as_str)
    }
}

fn write_added(name: &str, value: &str, written: &mut GoWriter) {
    written.line(&format!("header.Add({}, {value})", string_literal(name)));
}

/// Writes the header whose value `variable` takes from `call`, which may fail.
fn write_computed(name: &str, variable: &str, call: &str, written: &mut GoWriter) {
    written.blank_line();
    written.line(&format!("{variable}, err := {call}"));
    written.block("if err != nil", |failed| {
        failed.line("return seampact.Reply{}, err");
    });
    written.blank_line();
    write_added(name, variable, written);
}
