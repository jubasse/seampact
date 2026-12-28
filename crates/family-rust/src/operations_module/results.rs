//! The successes of an operation: an enum with a variant per status, and the struct each variant holds.

use seampact_code_model::is_nullable;
use seampact_ir::{Operation, Response, ResponseHeader, ResponseShape, ScalarType, TypeUse};
use seampact_plan::refusal_code::RESPONSE_BODY_MISSING;
use seampact_plan::server_forms::{Delivery, is_sensitive};
use seampact_plan::{JSON_MEDIA_TYPE, bodies};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::{OperationsModule, STRUCT_DERIVES, plain_field};
use crate::doc_comment::doc_comment;
use crate::rust_names::{BODY_FIELD, OperationOutcomeNames, ResponseNames};
use crate::rust_struct::write_struct;

const RESULT_DERIVES: &str = "#[derive(Clone, Debug, PartialEq)]";
/// The end of a media type whose body is JSON (RFC 6839).
const JSON_SUFFIX: &str = "+json";
const CONTENT_TYPE_HEADER: &str = "content-type";
/// The headers that frame a message, which the HTTP server writes.
const FRAMING_HEADERS: [&str; 3] = ["content-length", "transfer-encoding", "connection"];

/// The body of a success.
pub(super) enum SuccessBody {
    Empty,
    /// JSON of that Rust type.
    Json(String),
}

/// A success the handler answers.
pub(super) struct Success<'run> {
    pub(super) response: &'run Response,
    pub(super) names: &'run ResponseNames,
    pub(super) body: SuccessBody,
    pub(super) headers: Vec<AnsweredHeader<'run>>,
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
    ) {
        let mut successes = Vec::with_capacity(names.responses.len());

        for (index, response) in operation.responses.iter().enumerate() {
            // The boundary answers a status that has no name.
            if let Some(response_names) = names.responses.get(&response.status) {
                let response_at = at.below_index("responses", index);

                successes.extend(self.success(operation, response, response_names, &response_at));
            }
        }

        for success in &successes {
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
        self.reply_conversion(&names.result, &successes);
    }

    /// What `response` holds; none for a form that is refused.
    fn success<'run>(
        &mut self,
        operation: &Operation,
        response: &'run Response,
        names: &'run ResponseNames,
        at: &IrLocation,
    ) -> Option<Success<'run>> {
        let body = self.response_body(operation, response, at)?;
        let mut headers = Vec::with_capacity(names.headers.len());

        for (index, header) in response.headers.iter().enumerate() {
            if let Some(field) = names.headers.get(&header.name) {
                let header_at = at.below_index("headers", index);

                self.refuse_server_header(header, &body, &header_at);
                self.refuse_unwritten_header(header, &header_at);
                headers.push(AnsweredHeader { header, field });
            }
        }

        Some(Success {
            response,
            names,
            body,
            headers,
        })
    }

    fn response_body(
        &mut self,
        operation: &Operation,
        response: &Response,
        at: &IrLocation,
    ) -> Option<SuccessBody> {
        let shape_at = at.below(&["shape"]);
        let container = match &response.shape {
            ResponseShape::Empty => return Some(SuccessBody::Empty),
            ResponseShape::Item => None,
            ResponseShape::List => Some("Vec<"),
            ResponseShape::Table => Some("::std::collections::BTreeMap<String, "),
            ResponseShape::Page | ResponseShape::Binary | ResponseShape::Redirect => {
                self.refusals.waiting(
                    "response.shape",
                    &format!("A '{}' response", response.shape),
                    &shape_at,
                    Delivery::Consumer,
                );

                return None;
            }
            ResponseShape::Unknown(unknown) => {
                self.refusals.unknown_value(&shape_at, unknown.as_str());

                return None;
            }
        };
        let Some(body) = &response.body else {
            self.refusals.inconsistent(
                RESPONSE_BODY_MISSING,
                &format!("The '{}' response has no body", response.shape),
                at,
            );

            return None;
        };

        self.refuse_unwritten_media(response, at);
        self.refuse_envelope(operation, response);

        let type_text = self
            .types
            .type_text(body, &at.below(&["body"]), self.refusals);

        Some(SuccessBody::Json(match container {
            Some(opening) => format!("{opening}{type_text}>"),
            None => type_text,
        }))
    }

    fn refuse_unwritten_media(&mut self, response: &Response, at: &IrLocation) {
        let media = response.media.as_deref().unwrap_or("missing");

        if media != JSON_MEDIA_TYPE && !media.ends_with(JSON_SUFFIX) {
            self.refusals.waiting(
                "response.media",
                &format!("A '{media}' response body"),
                &at.below(&["media"]),
                Delivery::Consumer,
            );
        }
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

    /// Refuses a header the answer already has: a handler's value would be a second one.
    fn refuse_server_header(
        &mut self,
        header: &ResponseHeader,
        body: &SuccessBody,
        at: &IrLocation,
    ) {
        let name = header.name.to_ascii_lowercase();
        let is_media = name == CONTENT_TYPE_HEADER && matches!(body, SuccessBody::Json(_));

        if is_media || FRAMING_HEADERS.contains(&name.as_str()) {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::ResponseHeader,
                    &format!(
                        "The response header '{}', which the server writes itself,",
                        header.name
                    ),
                    at,
                )]);
        }
    }

    fn refuse_unwritten_header(&mut self, header: &ResponseHeader, at: &IrLocation) {
        if !is_written_as_text(&header.r#type) {
            self.refusals.waiting(
                "response.header.type",
                &format!(
                    "The response header '{}', which is no text, integer or boolean,",
                    header.name
                ),
                &at.below(&["type"]),
                Delivery::Consumer,
            );
        }
    }

    fn response_struct(&mut self, success: &Success<'_>) {
        let mut fields = Vec::with_capacity(success.headers.len() + 1);

        if let (Some(body), SuccessBody::Json(body_type)) = (&success.response.body, &success.body)
        {
            let mut field = plain_field(BODY_FIELD, body_type.clone());

            field.is_sensitive = is_sensitive(body);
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
        let SuccessBody::Json(body_type) = &success.body else {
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
