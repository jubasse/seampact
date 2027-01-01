//! What the boundary makes of an operation's success: the reply of its status, its body and its headers.

use seampact_code_model::{output_rights, root_schema};
use seampact_ir::{Operation, ResponseShape};
use seampact_plan::JSON_MEDIA_TYPE;

use super::OperationsModule;
use super::derived_headers::DerivedHeader;
use super::pages::{reads_page, write_page_reply};
use super::results::{AnsweredHeader, Success, SuccessBody, header_type};
use crate::rust_names::BODY_FIELD;
use crate::rust_types::TEXT;
use crate::rust_writer::{RustWriter, string_literal};

const NO_HEADERS: &str = "Headers::new()";

/// The JSON a reply is written from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BodySource {
    /// The body the handler answered.
    Handler,
    /// What is left of it once the hooks decided who sees its restricted members.
    Restricted,
}

impl OperationsModule<'_> {
    /// Writes the methods that turn the enum `result` of `operation` into a reply.
    pub(super) fn reply_conversion(
        &mut self,
        operation: &Operation,
        result: &str,
        successes: &[Success<'_>],
    ) {
        let source = if output_rights(operation).next().is_some() {
            BodySource::Restricted
        } else {
            BodySource::Handler
        };
        let has_page = successes
            .iter()
            .any(|success| matches!(success.body, SuccessBody::Page(_)));
        let reads_path = successes.iter().any(|success| {
            !matches!(success.body, SuccessBody::Empty)
                || success
                    .derived_headers
                    .iter()
                    .any(DerivedHeader::reads_path)
        });
        let raw_path = if reads_path { "raw_path" } else { "_raw_path" };
        let mut parameters = vec!["self".to_owned(), format!("{raw_path}: &str")];

        if has_page {
            parameters.push("raw_query: &str".to_owned());
            parameters.push("query: &::serde_json::Map<String, ::serde_json::Value>".to_owned());
        }

        if source == BodySource::Restricted {
            parameters.push("body: &RestrictedBody".to_owned());
        }

        self.writer.blank_line();
        self.writer.block(&format!("impl {result}"), |body| {
            if source == BodySource::Restricted {
                restricted_body(body, successes);
                body.blank_line();
            }

            body.line(
                "/// The reply the boundary sends, or the failure of a header HTTP cannot carry.",
            );
            body.signature(
                "pub(super) fn into_reply(",
                &parameters,
                ") -> Result<Reply, Failure> {",
            );
            body.indented(|method| {
                method.block("match self", |arms| {
                    for success in successes {
                        reply_arm(arms, success, source);
                    }
                });
            });
            body.line("}");
        });
    }
}

/// Writes the method that gives the hooks the JSON of the body, tagged with the schema their pointers start at.
fn restricted_body(body: &mut RustWriter, successes: &[Success<'_>]) {
    body.line(
        "/// The JSON of the body, from which the boundary takes what the caller may not see.",
    );
    body.block(
        "pub(super) fn restricted_body(&self) -> Result<RestrictedBody, Failure>",
        |method| {
            method.block("match self", |arms| {
                for success in successes {
                    restricted_body_arm(arms, success);
                }
            });
        },
    );
}

fn restricted_body_arm(arms: &mut RustWriter, success: &Success<'_>) {
    let variant = &success.names.variant;

    if matches!(success.body, SuccessBody::Empty) {
        arms.line(&format!(
            "Self::{variant}(_) => RestrictedBody::unrestricted(&()),"
        ));

        return;
    }

    let items = if matches!(success.body, SuccessBody::Page(_)) {
        format!("{BODY_FIELD}.items")
    } else {
        BODY_FIELD.to_owned()
    };
    let Some(schema) = root_schema(success.response) else {
        arms.line(&format!(
            "Self::{variant}(response) => RestrictedBody::unrestricted(&response.{items}),"
        ));

        return;
    };
    let constructor = if success.response.shape == ResponseShape::Table {
        "table"
    } else {
        "new"
    };

    arms.block(&format!("Self::{variant}(response) =>"), |arm| {
        arm.binding("schema", &string_literal(schema.as_str()));
        arm.blank_line();
        arm.line(&format!(
            "RestrictedBody::{constructor}(schema, &response.{items})"
        ));
    });
}

fn reply_arm(arms: &mut RustWriter, success: &Success<'_>, source: BodySource) {
    let variant = &success.names.variant;
    let status = success.response.status;
    let has_headers = !success.headers.is_empty() || !success.derived_headers.is_empty();
    let is_empty = matches!(success.body, SuccessBody::Empty);

    if is_empty && !has_headers {
        arms.line(&format!(
            "Self::{variant}(_) => EmptyResponse::new({status}).reply({NO_HEADERS}),"
        ));

        return;
    }

    let headers = if has_headers { "headers" } else { NO_HEADERS };

    let reads_body = !is_empty
        && (source == BodySource::Handler
            || success
                .derived_headers
                .iter()
                .any(DerivedHeader::is_entity_tag));
    let is_restricted = source == BodySource::Restricted;
    let reads_response = match &success.body {
        SuccessBody::Page(page) => reads_page(success, page, is_restricted),
        SuccessBody::Empty | SuccessBody::Json(_) => reads_body || !success.headers.is_empty(),
    };
    let response = if reads_response { "response" } else { "_" };

    arms.block(&format!("Self::{variant}({response}) =>"), |arm| {
        match success.body {
            SuccessBody::Empty => {
                arm.line(&format!("let contract = EmptyResponse::new({status});"));
            }
            // The table of the page holds its status and media type.
            SuccessBody::Page(_) => {}
            SuccessBody::Json(_) => {
                let media = success.response.media.as_deref().unwrap_or(JSON_MEDIA_TYPE);

                arm.call(
                    "let contract = JsonResponse::new(",
                    &[status.to_string(), string_literal(media)],
                    ");",
                );
            }
        }

        if has_headers {
            arm.line("let mut headers = Headers::new();");
        }

        for header in &success.headers {
            arm.blank_line();
            append_header(arm, header);
        }

        for header in &success.derived_headers {
            arm.blank_line();
            header.append(arm);
        }

        arm.blank_line();

        let line = match (&success.body, source) {
            (SuccessBody::Page(page), _) => {
                write_page_reply(arm, page, headers, is_restricted);

                return;
            }
            (SuccessBody::Empty, _) => format!("contract.reply({headers})"),
            (SuccessBody::Json(_), BodySource::Handler) => {
                format!("contract.reply({headers}, raw_path, &response.{BODY_FIELD})")
            }
            (SuccessBody::Json(_), BodySource::Restricted) => {
                format!("contract.reply({headers}, raw_path, body)")
            }
        };

        arm.line(&line);
    });
}

fn append_header(arm: &mut RustWriter, answered: &AnsweredHeader<'_>) {
    let AnsweredHeader { header, field } = answered;
    let name = string_literal(&header.name);
    let written = |value: &str| {
        if header_type(&header.r#type) == TEXT {
            value.to_owned()
        } else {
            format!("{value}.to_string()")
        }
    };
    let field = format!("response.{field}");

    if header.required {
        arm.call("headers.append(", &[name, written(&field)], ");");

        return;
    }

    arm.block(&format!("if let Some(value) = {field}"), |some| {
        some.call("headers.append(", &[name, written("value")], ");");
    });
}
