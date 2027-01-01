//! The values of the successes of an operation.

use seampact_code_model::rights_of_response;
use seampact_ir::{CallerKind, Operation, Response, ResponseShape, WireFormat};
use seampact_plan::bodies::{AbsentRendering, success_envelope};
use seampact_plan::headers::ResponseHeaderEntry;
use seampact_plan::is_answered_by_boundary;
use seampact_target::{IrLocation, NotGeneratedForm, TargetFailure, refuse_not_generated_yet};

use super::ContractTables;
use super::templates::template_literal;
use crate::go_literal::string_literal;
use crate::go_value::keyed_value;
use crate::operations_module::derived_headers;

impl ContractTables<'_, '_> {
    /// The value of each success of `operation`; a 304 is left out, since the runtime derives it.
    pub(super) fn response_contracts(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<Vec<String>, TargetFailure> {
        self.refuse_unknown_callers(operation, at);

        operation
            .responses
            .iter()
            .enumerate()
            .filter(|(_, response)| !is_answered_by_boundary(response))
            .map(|(index, response)| {
                self.response_contract(operation, response, &at.below_index("responses", index))
            })
            .collect()
    }

    fn response_contract(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
    ) -> Result<String, TargetFailure> {
        let mut entries = vec![("Status".to_owned(), response.status.to_string())];
        let media = response.body.as_ref().and(response.media.as_deref());

        if let Some(media) = media {
            entries.push(("Media".to_owned(), string_literal(media)));
        }

        entries.extend(self.envelope_entries(operation, response));

        let is_tagged = operation.cache.as_ref().is_some_and(|cache| cache.etag);

        // A reply without a body has no tag.
        if is_tagged && media.is_some() {
            entries.push(("ETag".to_owned(), "true".to_owned()));

            if rights_of_response(operation, response).next().is_some() {
                entries.push(("Restricted".to_owned(), "true".to_owned()));
            }
        }

        let success_headers = self.success_headers(operation, response, at)?;

        if !success_headers.is_empty() {
            entries.push((
                "SuccessHeaders".to_owned(),
                format!("[]string{{{}}}", success_headers.join(", ")),
            ));
        }

        Ok(keyed_value("", &entries))
    }

    /// The format's envelope of the body of `response`, empty when the payload is the body.
    fn envelope_entries(
        &mut self,
        operation: &Operation,
        response: &Response,
    ) -> Vec<(String, String)> {
        let format_id = operation.format.as_str();
        // An unresolved format is refused with the error format.
        let Some(format) = self.ir.formats.get(format_id) else {
            return Vec::new();
        };
        let (shape_name, shape) = match &response.shape {
            ResponseShape::Item => ("item", &format.success.item),
            ResponseShape::List => ("list", &format.success.list),
            ResponseShape::Table => ("table", &format.success.table),
            // Its paging style renders a page, which has no envelope.
            ResponseShape::Page => {
                self.refuse_page_additions(format_id, format);

                return Vec::new();
            }
            // An empty reply has no envelope; the others are refused where the replies are written.
            ResponseShape::Empty
            | ResponseShape::Binary
            | ResponseShape::Redirect
            | ResponseShape::Unknown(_) => return Vec::new(),
        };
        let mut unrendered = Vec::new();
        let success = success_envelope(self.ir, operation, response, None, &mut unrendered);

        self.refusals.add_at_free_places(unrendered);

        let Some(envelope) = success.envelope else {
            return Vec::new();
        };
        let body_at =
            IrLocation::root().below(&["formats", format_id, "success", shape_name, "body"]);
        let body = template_literal(&shape.body, &body_at, self.refusals);
        let mut entries = vec![("Envelope".to_owned(), body)];

        if envelope.absent == AbsentRendering::Null {
            entries.push(("AbsentNull".to_owned(), "true".to_owned()));
        }

        entries
    }

    /// Refuses what the format `format_id` adds to a page, as the plan does for the shapes that have an envelope.
    fn refuse_page_additions(&mut self, format_id: &str, format: &WireFormat) {
        let format_at = IrLocation::root().below(&["formats", format_id]);
        let mut refusals = Vec::new();

        if !format.meta.is_empty() {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::FormatMeta,
                "The format's meta members",
                &format_at.below(&["meta"]),
            ));
        }

        if !format.success.page.headers.is_empty() {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::FormatSuccessHeaders,
                "A success format header",
                &format_at.below(&["success", "page", "headers"]),
            ));
        }

        self.refusals.add_at_free_places(refusals);
    }

    /// The names of the headers a 304 leaves out, as string literals.
    fn success_headers(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
    ) -> Result<Vec<String>, TargetFailure> {
        let headers = derived_headers(self.ir, operation, response, at, self.mount, self.refusals)?;

        Ok(headers
            .iter()
            .filter_map(|header| match header {
                ResponseHeaderEntry::Text { name, .. }
                | ResponseHeaderEntry::SuccessorLink { name, .. } => Some(string_literal(name)),
                // A 304 keeps the tag of a version.
                ResponseHeaderEntry::EntityTag { .. } => None,
            })
            .collect())
    }

    /// The function that serves the operation writes the directive of each kind of caller it knows.
    fn refuse_unknown_callers(&mut self, operation: &Operation, at: &IrLocation) {
        let Some(cache) = &operation.cache else {
            return;
        };
        let kinds_at = at.below(&["cache"]);

        for (index, entry) in cache.per_caller_kind.iter().enumerate() {
            match &entry.caller {
                CallerKind::Anonymous | CallerKind::Identified => {}
                CallerKind::Unknown(unknown) => self.refusals.unknown_value(
                    &kinds_at
                        .below_index("perCallerKind", index)
                        .below(&["caller"]),
                    unknown.as_str(),
                ),
            }
        }
    }
}
