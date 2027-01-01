//! The headers the boundary writes on a success by itself: the entity tag of a versioned item, and those of a deprecated
//! operation.

use seampact_ir::{Operation, Response, ResponseShape, TypeUse};
use seampact_json::pointer_below;
use seampact_plan::refusal_code::CONCURRENCY_ETAG_FIELD;
use seampact_plan::server_forms::{
    Delivery, ResponseHeaderEntries, ResponseHeaderEntry, ResponseHeaderValue,
};
use seampact_target::{IrLocation, TargetFailure};

use super::OperationsModule;
use super::replies::{output_rights, root_schema};
use crate::rust_names::BODY_FIELD;
use crate::rust_writer::{RustWriter, string_literal};

/// A header the boundary writes on a success.
pub(super) struct DerivedHeader {
    name: String,
    value: DerivedValue,
}

enum DerivedValue {
    Text(String),
    SuccessorLink {
        /// The constant that reads the path of the request.
        request: String,
        /// The path of the successor, under the mount.
        path: String,
        relation: String,
    },
    EntityTag {
        /// The member of the item, as the contract writes it.
        property: String,
        /// The same member of the Rust type.
        field: String,
    },
}

impl DerivedHeader {
    pub(super) fn reads_path(&self) -> bool {
        matches!(self.value, DerivedValue::SuccessorLink { .. })
    }

    pub(super) fn is_entity_tag(&self) -> bool {
        matches!(self.value, DerivedValue::EntityTag { .. })
    }

    /// Writes the statements that add the header to `headers`.
    pub(super) fn append(&self, arm: &mut RustWriter) {
        let name = string_literal(&self.name);
        let value = match &self.value {
            DerivedValue::Text(text) => string_literal(text),
            DerivedValue::SuccessorLink {
                request,
                path,
                relation,
            } => {
                arm.call_after(
                    "let link =",
                    "successor_link(",
                    &[
                        format!("&super::contract::{request}"),
                        "raw_path".to_owned(),
                        string_literal(path),
                        string_literal(relation),
                    ],
                    ")?;",
                );

                "link".to_owned()
            }
            DerivedValue::EntityTag { property, field } => {
                arm.call_after(
                    "let tag =",
                    "entity_tag(",
                    &[
                        string_literal(property),
                        format!("&response.{BODY_FIELD}.{field}"),
                    ],
                    ")?;",
                );

                "tag".to_owned()
            }
        };

        arm.call("headers.append(", &[name, value], ");");
    }
}

impl OperationsModule<'_> {
    /// The headers the boundary writes on `response`, in the order Node sends them: the entity tag first.
    pub(super) fn derived_headers(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
    ) -> Result<Vec<DerivedHeader>, TargetFailure> {
        let entries =
            ResponseHeaderEntries::new(self.ir, self.refusals).of(operation, response, at)?;
        let mut headers: Vec<DerivedHeader> = entries
            .into_iter()
            .filter_map(|entry| self.derived_header(operation, response, entry, at))
            .collect();

        headers.sort_by_key(|header| !header.is_entity_tag());

        Ok(headers)
    }

    fn derived_header(
        &mut self,
        operation: &Operation,
        response: &Response,
        entry: ResponseHeaderEntry,
        at: &IrLocation,
    ) -> Option<DerivedHeader> {
        let value = match entry.value {
            ResponseHeaderValue::Text(text) => DerivedValue::Text(text),
            ResponseHeaderValue::SuccessorLink { path, rel } => DerivedValue::SuccessorLink {
                // A name that is missing was refused with the names.
                request: format!(
                    "{}_REQUEST",
                    self.names.table_prefix(operation.id.as_str())?
                ),
                path: format!("{}{path}", self.mount),
                relation: rel,
            },
            ResponseHeaderValue::EntityTag { field: property } => {
                let Some(field) = self.item_field(response, &property) else {
                    self.refusals.inconsistent(
                        CONCURRENCY_ETAG_FIELD,
                        &format!(
                            "The body of the response has no property '{property}' to write its ETag from"
                        ),
                        &at.below(&["body"]),
                    );

                    return None;
                };

                self.refuse_restricted_tag(operation, response, &property, at);

                DerivedValue::EntityTag { property, field }
            }
        };

        Some(DerivedHeader {
            name: entry.name,
            value,
        })
    }

    /// Refuses an entity tag written from the member `property` of a reply when the caller may have no right to it.
    fn refuse_restricted_tag(
        &mut self,
        operation: &Operation,
        response: &Response,
        property: &str,
        at: &IrLocation,
    ) {
        let pointer = pointer_below("", &[property]);

        let is_restricted = output_rights(operation).any(|(_, field_right)| {
            field_right.pointer == pointer && root_schema(response) == Some(&field_right.schema)
        });

        if is_restricted {
            self.refusals.waiting(
                "fieldRight.entityTag",
                &format!("An ETag written from '{property}', a member that asks a right"),
                &at.below(&["body"]),
                Delivery::Consumer,
            );
        }
    }

    /// The Rust field of the member `property` of the item `response` answers.
    fn item_field(&self, response: &Response, property: &str) -> Option<String> {
        let (ResponseShape::Item, Some(TypeUse::Ref(item))) = (&response.shape, &response.body)
        else {
            return None;
        };

        self.names
            .fields
            .get(item.schema.as_str())?
            .get(property)
            .cloned()
    }
}
