//! The successes of an operation: an enum with a variant per status, and the struct each variant holds.

use seampact_code_model::{is_nullable, refuse_unheld_rights};
use seampact_ir::{Operation, Response, ResponseHeader, ResponseShape, ScalarType, TypeUse};
use seampact_plan::bodies;
use seampact_plan::server_forms::{
    Refusals, is_sensitive, refuse_header_type, refuse_missing_body, refuse_server_header,
    refuse_unwritten_media, refuse_unwritten_shape,
};
use seampact_target::{IrLocation, NotGeneratedForm, TargetFailure, refuse_not_generated_yet};

use super::derived_headers::DerivedHeader;
use super::pages::PageBody;
use super::{OperationsModule, STRUCT_DERIVES, plain_field};
use crate::doc_comment::doc_comment;
use crate::rust_names::{BODY_FIELD, OperationOutcomeNames, ResponseNames};
use crate::rust_struct::write_struct;

const CACHE_CONTROL_HEADER: &str = "cache-control";
const ETAG_HEADER: &str = "etag";

const RESULT_DERIVES: &str = "#[derive(Clone, Debug, PartialEq)]";
/// The body of a success.
pub(super) enum SuccessBody {
    Empty,
    /// JSON of that Rust type.
    Json(String),
    /// A page, which the boundary renders from what the handler returns.
    Page(PageBody),
}

impl SuccessBody {
    /// The Rust type of the `body` field; none without a body.
    fn type_text(&self) -> Option<&str> {
        match self {
            Self::Empty => None,
            Self::Json(type_text) => Some(type_text),
            Self::Page(page) => Some(&page.type_name),
        }
    }
}

/// A success the handler answers.
pub(super) struct Success<'run> {
    pub(super) response: &'run Response,
    pub(super) names: &'run ResponseNames,
    pub(super) body: SuccessBody,
    pub(super) headers: Vec<AnsweredHeader<'run>>,
    pub(super) derived_headers: Vec<DerivedHeader>,
}

/// A header the handler answers.
pub(super) struct AnsweredHeader<'run> {
    pub(super) header: &'run ResponseHeader,
    pub(super) field: &'run str,
}

impl OperationsModule<'_> {
    pub(super) fn results(
        &mut self,
        operation: &Operation,
        names: &OperationOutcomeNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let mut successes = Vec::with_capacity(names.responses.len());

        for (index, response) in operation.responses.iter().enumerate() {
            // The boundary answers a status that has no name.
            if let Some(response_names) = names.responses.get(&response.status) {
                let response_at = at.below_index("responses", index);

                successes.extend(self.success(
                    operation,
                    names,
                    response,
                    response_names,
                    &response_at,
                )?);
            }
        }

        for success in &successes {
            if let SuccessBody::Page(page) = &success.body {
                self.page_struct(page);
            }

            self.response_struct(success);
        }

        self.writer.blank_line();
        self.writer.line(RESULT_DERIVES);
        self.writer
            .block(&format!("pub enum {}", names.result), |body| {
                for success in &successes {
                    let ResponseNames {
                        type_name, variant, ..
                    } = success.names;

                    body.line(&format!("{variant}({type_name}),"));
                }
            });

        self.body_conversion(&names.result, &successes);
        self.reply_conversion(operation, &names.result, &successes);
        refuse_unheld_rights(operation, at, self.refusals);

        Ok(())
    }

    /// What `response` holds; none for a form that is refused.
    fn success<'run>(
        &mut self,
        operation: &Operation,
        outcome: &OperationOutcomeNames,
        response: &'run Response,
        names: &'run ResponseNames,
        at: &IrLocation,
    ) -> Result<Option<Success<'run>>, TargetFailure> {
        let Some(body) = self.response_body(operation, outcome, response, at) else {
            return Ok(None);
        };
        let mut headers = Vec::with_capacity(names.headers.len());

        for (index, header) in response.headers.iter().enumerate() {
            if let Some(field) = names.headers.get(&header.name) {
                let header_at = at.below_index("headers", index);

                refuse_server_header(response, header, &header_at, self.refusals);
                refuse_cache_header(operation, header, &header_at, self.refusals);
                self.refuse_unwritten_header(header, &header_at);
                headers.push(AnsweredHeader { header, field });
            }
        }

        let derived_headers = self.derived_headers(operation, response, at)?;

        Ok(Some(Success {
            response,
            names,
            body,
            headers,
            derived_headers,
        }))
    }

    fn response_body(
        &mut self,
        operation: &Operation,
        outcome: &OperationOutcomeNames,
        response: &Response,
        at: &IrLocation,
    ) -> Option<SuccessBody> {
        let container = match &response.shape {
            ResponseShape::Empty => return Some(SuccessBody::Empty),
            ResponseShape::Item | ResponseShape::Page => None,
            ResponseShape::List => Some("Vec<"),
            ResponseShape::Table => Some("::std::collections::BTreeMap<String, "),
            ResponseShape::Binary | ResponseShape::Redirect | ResponseShape::Unknown(_) => {
                refuse_unwritten_shape(response, at, self.refusals);

                return None;
            }
        };
        let Some(body) = &response.body else {
            refuse_missing_body(response, at, self.refusals);

            return None;
        };

        refuse_unwritten_media(response, at, self.refusals);

        // The paging style writes the whole body of a page, so no format adds to it.
        if response.shape == ResponseShape::Page {
            return self
                .page_body(operation, outcome, response, body, at)
                .map(SuccessBody::Page);
        }

        self.refuse_envelope(operation, response);

        let type_text = self
            .types
            .type_text(body, &at.below(&["body"]), self.refusals);

        Some(SuccessBody::Json(match container {
            Some(opening) => format!("{opening}{type_text}>"),
            None => type_text,
        }))
    }

    /// Refuses a format that writes more than the handler's body, once for all the operations that have it.
    fn refuse_envelope(&mut self, operation: &Operation, response: &Response) {
        let mut refusals = Vec::new();
        let success = bodies::success_envelope(self.ir, operation, response, None, &mut refusals);

        if success.envelope.is_some() {
            let format = operation.format.as_str();
            let shape = response.shape.as_str();
            let body_at = IrLocation::root().below(&["formats", format, "success", shape, "body"]);

            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::FormatSuccessEnvelope,
                "A success body with members around the payload",
                &body_at,
            ));
        }

        self.refusals.add_at_free_places(refusals);
    }

    fn refuse_unwritten_header(&mut self, header: &ResponseHeader, at: &IrLocation) {
        if !is_written_as_text(&header.r#type) {
            refuse_header_type(header, at, self.refusals);
        }
    }

    fn response_struct(&mut self, success: &Success<'_>) {
        let mut fields = Vec::with_capacity(success.headers.len() + 1);

        if let (Some(body), Some(body_type)) = (&success.response.body, success.body.type_text()) {
            let mut field = plain_field(BODY_FIELD, body_type.to_owned());

            // A page redacts its own items.
            field.is_sensitive =
                !matches!(success.body, SuccessBody::Page(_)) && is_sensitive(body);
            fields.push(field);
        }

        for AnsweredHeader { header, field } in &success.headers {
            let plain = header_type(&header.r#type);
            let type_text = if header.required {
                plain.to_owned()
            } else {
                format!("Option<{plain}>")
            };
            let mut field = plain_field(field, type_text);

            field.is_sensitive = is_sensitive(&header.r#type);
            fields.push(field);
        }

        let docs = success.response.docs.as_ref();

        self.writer.blank_line();
        self.writer
            .lines(&docs.map(doc_comment).unwrap_or_default());
        write_struct(
            &mut self.writer,
            STRUCT_DERIVES,
            &success.names.type_name,
            &fields,
        );
    }

    /// Lets a handler write `Ok(task.into())` when its only success is a body without headers.
    fn body_conversion(&mut self, result: &str, successes: &[Success<'_>]) {
        let [success] = successes else {
            return;
        };
        let Some(body_type) = success.body.type_text() else {
            return;
        };

        if !success.headers.is_empty() {
            return;
        }

        let ResponseNames {
            type_name, variant, ..
        } = success.names;

        self.writer.blank_line();
        self.writer
            .block(&format!("impl From<{body_type}> for {result}"), |body| {
                body.block(&format!("fn from(body: {body_type}) -> Self"), |method| {
                    let line = format!("Self::{variant}({type_name} {{ body }})");

                    // `rustfmt` keeps a struct value that is the only argument beside its call as far as the line goes.
                    if method.fits(&line) {
                        method.line(&line);
                    } else {
                        method.line(&format!("Self::{variant}("));
                        method.indented(|inner| inner.line(&format!("{type_name} {{ body }},")));
                        method.line(")");
                    }
                });
            });
    }
}

/// Refuses `header`, which the handler answers, when the cache of `operation` writes it: the handler's value would be lost,
/// or sent beside the contract's.
fn refuse_cache_header(
    operation: &Operation,
    header: &ResponseHeader,
    at: &IrLocation,
    refusals: &mut Refusals,
) {
    let Some(cache) = &operation.cache else {
        return;
    };
    let is_written = header.name.eq_ignore_ascii_case(CACHE_CONTROL_HEADER)
        || (cache.etag && header.name.eq_ignore_ascii_case(ETAG_HEADER));

    if is_written {
        refusals.add_at_free_places(vec![refuse_not_generated_yet(
            NotGeneratedForm::ResponseHeader,
            &format!(
                "The response header '{}', which the cache of the operation writes itself,",
                header.name
            ),
            at,
        )]);
    }
}

fn is_written_as_text(type_use: &TypeUse) -> bool {
    !is_nullable(type_use)
        && matches!(
            type_use,
            TypeUse::Scalar(scalar)
                if matches!(scalar.r#type, ScalarType::String | ScalarType::Integer | ScalarType::Boolean)
        )
}

/// The type of a header that is written as text; text for one that is refused.
pub(super) fn header_type(type_use: &TypeUse) -> &'static str {
    match type_use {
        TypeUse::Scalar(scalar) => match scalar.r#type {
            ScalarType::Integer => "i64",
            ScalarType::Boolean => "bool",
            ScalarType::String | ScalarType::Number | ScalarType::Unknown(_) => "String",
        },
        _ => "String",
    }
}
