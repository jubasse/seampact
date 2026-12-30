//! What the boundary makes of an operation's success: the reply of its status, its body and its headers.

use seampact_plan::JSON_MEDIA_TYPE;

use super::OperationsModule;
use super::derived_headers::DerivedHeader;
use super::results::{AnsweredHeader, Success, SuccessBody, header_type};
use crate::rust_names::BODY_FIELD;
use crate::rust_types::TEXT;
use crate::rust_writer::{RustWriter, string_literal};

const NO_HEADERS: &str = "Headers::new()";

impl OperationsModule<'_> {
    /// Writes the method that turns the enum `result` into a reply.
    pub(super) fn reply_conversion(&mut self, result: &str, successes: &[Success<'_>]) {
        let reads_path = successes.iter().any(|success| {
            matches!(success.body, SuccessBody::Json(_))
                || success
                    .derived_headers
                    .iter()
                    .any(DerivedHeader::reads_path)
        });
        let raw_path = if reads_path { "raw_path" } else { "_raw_path" };
        let signature =
            format!("pub(super) fn into_reply(self, {raw_path}: &str) -> Result<Reply, Failure>");

        self.writer.blank_line();
        self.writer.block(&format!("impl {result}"), |body| {
            body.line(
                "/// The reply the boundary sends, or the failure of a header HTTP cannot carry.",
            );
            body.block(&signature, |method| {
                method.block("match self", |arms| {
                    for success in successes {
                        reply_arm(arms, success);
                    }
                });
            });
        });
    }
}

fn reply_arm(arms: &mut RustWriter, success: &Success<'_>) {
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

    let response = if is_empty && success.headers.is_empty() {
        "_"
    } else {
        "response"
    };

    arms.block(&format!("Self::{variant}({response}) =>"), |arm| {
        match success.body {
            SuccessBody::Empty => {
                arm.line(&format!("let contract = EmptyResponse::new({status});"));
            }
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
        arm.line(&match success.body {
            SuccessBody::Empty => format!("contract.reply({headers})"),
            SuccessBody::Json(_) => {
                format!("contract.reply({headers}, raw_path, &response.{BODY_FIELD})")
            }
        });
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
