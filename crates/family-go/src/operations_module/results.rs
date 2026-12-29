//! The successes of an operation: a sealed interface, and the struct of each status that turns itself into a reply.

use seampact_code_model::is_nullable;
use seampact_ir::{Operation, Response, ResponseHeader, ResponseShape, ScalarType, TypeUse};
use seampact_plan::JSON_MEDIA_TYPE;
use seampact_plan::refusal_code::RESPONSE_BODY_MISSING;
use seampact_plan::server_forms::{Delivery, FORMAT_DATE_TIME};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::{OperationsModule, StructMember};
use crate::doc_comment::declaration_comment;
use crate::go_literal::string_literal;
use crate::go_types::RUNTIME_PACKAGE;
use crate::go_value::one_line_value;
use crate::go_writer::GoWriter;
use crate::operation_names::{BODY_FIELD, OperationNames, ResponseNames};
use crate::value_walk::{Place, VALUE};

const HTTP_PACKAGE: &str = "net/http";
const TEXT_CONVERSION_PACKAGE: &str = "strconv";
/// The end of a media type whose body is JSON (RFC 6839).
const JSON_SUFFIX: &str = "+json";
const CONTENT_TYPE_HEADER: &str = "content-type";
/// The headers that frame a message, which the HTTP server writes.
const FRAMING_HEADERS: [&str; 3] = ["content-length", "transfer-encoding", "connection"];
/// The receiver of each method of a response.
const RESPONSE: &str = "r";
const RETURN_TYPES: &str = "(seampact.Reply, error)";

/// What a reply holds of the contract's type `item`.
#[derive(Clone, Copy)]
struct ReplyBody<'run> {
    item: &'run TypeUse,
    holds: Holds,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    Item,
    List,
    Table,
}

impl<'run> OperationsModule<'_, 'run> {
    pub(super) fn results(
        &mut self,
        operation: &'run Operation,
        names: &'run OperationNames,
        at: &IrLocation,
    ) {
        let result = &names.result;
        let method = format!("{}()", unexported(result));

        self.imports.module(RUNTIME_PACKAGE);
        self.writer.blank_line();
        self.writer.line(&format!(
            "// {result} is a success of {}: one of the responses below.",
            operation.id
        ));
        self.writer
            .block(&format!("type {result} interface"), |body| {
                body.line(&format!("{method} {RETURN_TYPES}"));
            });

        for (index, response) in operation.responses.iter().enumerate() {
            // The boundary answers a status that has no name.
            if let Some(response_names) = names.responses.get(&response.status) {
                let response_at = at.below_index("responses", index);

                self.response(operation, response, response_names, &method, &response_at);
            }
        }
    }

    fn response(
        &mut self,
        operation: &Operation,
        response: &'run Response,
        names: &ResponseNames,
        method: &str,
        at: &IrLocation,
    ) {
        let body = self.reply_body(response, at);
        let mut members = Vec::with_capacity(names.headers.len() + 1);

        if let Some(ReplyBody { item, holds }) = body {
            let item_type =
                self.types
                    .type_text(item, &at.below(&["body"]), &mut self.imports, self.refusals);
            let type_text = match holds {
                Holds::Item => item_type,
                Holds::List => format!("[]{item_type}"),
                Holds::Table => format!("map[string]{item_type}"),
            };

            members.push(self.answered_member(BODY_FIELD, type_text, item));
        }

        let mut written_headers = GoWriter::new();

        for (index, header) in response.headers.iter().enumerate() {
            if let Some(field) = names.headers.get(&header.name) {
                let header_at = at.below_index("headers", index);

                self.refuse_server_header(header, body.is_some(), &header_at);
                members.extend(self.header(header, field, &header_at, &mut written_headers));
            }
        }

        let type_name = &names.type_name;
        let status = response.status;
        let sentence = format!("{type_name} is the {status} of {}.", operation.id);
        let docs = response.docs.clone().unwrap_or_default();

        self.structure(
            type_name,
            &declaration_comment(&sentence, &docs, None),
            members,
        );

        let checks = self.body_checks(body, status, operation);
        let headers = written_headers.finish();

        self.reply_method(
            type_name,
            method,
            status,
            body.is_some(),
            &headers,
            !checks.is_empty(),
        );

        if !checks.is_empty() {
            self.check_method(type_name, &checks);
        }
    }

    /// What `response` holds; none for an empty one, and for a form that is refused.
    fn reply_body(&mut self, response: &'run Response, at: &IrLocation) -> Option<ReplyBody<'run>> {
        let shape_at = at.below(&["shape"]);
        let holds = match &response.shape {
            ResponseShape::Empty => return None,
            ResponseShape::Item => Holds::Item,
            ResponseShape::List => Holds::List,
            ResponseShape::Table => Holds::Table,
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
        let Some(item) = &response.body else {
            self.refusals.inconsistent(
                RESPONSE_BODY_MISSING,
                &format!("The '{}' response has no body", response.shape),
                at,
            );

            return None;
        };
        let media = response.media.as_deref().unwrap_or("missing");

        if media != JSON_MEDIA_TYPE && !media.ends_with(JSON_SUFFIX) {
            self.refusals.waiting(
                "response.media",
                &format!("A '{media}' response body"),
                &at.below(&["media"]),
                Delivery::Consumer,
            );
        }

        Some(ReplyBody { item, holds })
    }

    /// Refuses a header the reply already has: a handler's value would be a second one.
    fn refuse_server_header(&mut self, header: &ResponseHeader, has_body: bool, at: &IrLocation) {
        let name = header.name.to_ascii_lowercase();
        let is_media = name == CONTENT_TYPE_HEADER && has_body;

        if is_media || FRAMING_HEADERS.contains(&name.as_str()) {
            let description = format!(
                "The response header '{}', which the server writes itself,",
                header.name
            );

            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::ResponseHeader,
                    &description,
                    at,
                )]);
        }
    }

    /// The field of `header`, whose statement goes to `written`; none for a type that is refused.
    fn header(
        &mut self,
        header: &ResponseHeader,
        field: &str,
        at: &IrLocation,
        written: &mut GoWriter,
    ) -> Option<StructMember> {
        let type_at = at.below(&["type"]);
        let place = format!("{RESPONSE}.{field}");
        let held = if header.required {
            place.clone()
        } else {
            format!("*{place}")
        };
        let Some((text, package)) = header_text(&header.r#type, &held, &place) else {
            self.refusals.waiting(
                "response.header.type",
                &format!(
                    "The response header '{}', which is no text, integer or boolean,",
                    header.name
                ),
                &type_at,
                Delivery::Consumer,
            );

            return None;
        };

        if let Some(package) = package {
            self.imports.standard(package);
        }

        let set = format!("header.Set({}, {text})", string_literal(&header.name));
        let plain =
            self.types
                .type_text(&header.r#type, &type_at, &mut self.imports, self.refusals);
        let type_text = if header.required {
            written.line(&set);

            plain
        } else {
            written.blank_line();
            written.block(&format!("if {place} != nil"), |some| some.line(&set));
            written.blank_line();

            format!("*{plain}")
        };
        let mut member = self.answered_member(field, type_text, &header.r#type);

        member.printed.log_key.clone_from(&header.name);

        Some(member)
    }

    /// The statements that refuse what the contract does not allow in the body; none when its type allows no more.
    fn body_checks(
        &mut self,
        body: Option<ReplyBody<'run>>,
        status: i64,
        operation: &Operation,
    ) -> String {
        let Some(ReplyBody { item, holds }) = body else {
            return String::new();
        };
        let place = Place::new(&format!("{RESPONSE}.{BODY_FIELD}"));
        let context = format!("the body of the {status} of {} at #", operation.id);
        let mut statements = GoWriter::new();

        match holds {
            Holds::Item => {
                self.checks
                    .check(&place, item, &context, &mut self.imports, &mut statements);
            }
            Holds::List => {
                self.checks
                    .check_items(&place, item, &context, &mut self.imports, &mut statements);
            }
            Holds::Table => {
                let context = format!("a member of {context}");
                let mut checked = GoWriter::new();

                self.checks.check(
                    &Place::new(VALUE),
                    item,
                    &context,
                    &mut self.imports,
                    &mut checked,
                );

                let checked = checked.finish();

                if !checked.is_empty() {
                    statements.block(
                        &format!("for _, {VALUE} := range {}", place.text()),
                        |each| {
                            each.line(checked.trim_end());
                        },
                    );
                }
            }
        }

        statements.finish().trim_end().to_owned()
    }

    fn reply_method(
        &mut self,
        type_name: &str,
        method: &str,
        status: i64,
        has_body: bool,
        headers: &str,
        is_checked: bool,
    ) {
        let mut entries = vec![("Status".to_owned(), status.to_string())];

        if !headers.is_empty() {
            entries.push(("Header".to_owned(), "header".to_owned()));
        }

        if has_body {
            entries.push(("Body".to_owned(), format!("{RESPONSE}.{BODY_FIELD}")));
        }

        let reply = one_line_value("seampact.Reply", &entries);
        let error = if is_checked {
            format!("{RESPONSE}.check()")
        } else {
            "nil".to_owned()
        };
        let receiver = if has_body || !headers.is_empty() {
            format!("{RESPONSE} {type_name}")
        } else {
            type_name.to_owned()
        };

        self.writer.blank_line();
        self.writer.block(
            &format!("func ({receiver}) {method} {RETURN_TYPES}"),
            |body| {
                if !headers.is_empty() {
                    body.line("header := http.Header{}");
                    body.line(headers.trim_end());
                    body.blank_line();
                }

                body.line(&format!("return {reply}, {error}"));
            },
        );

        if !headers.is_empty() {
            self.imports.standard(HTTP_PACKAGE);
        }
    }

    fn check_method(&mut self, type_name: &str, checks: &str) {
        self.writer.blank_line();
        self.writer
            .line("// check refuses what the contract does not allow in the body.");
        self.writer.block(
            &format!("func ({RESPONSE} {type_name}) check() error"),
            |body| {
                body.line(checks);
                body.blank_line();
                body.line("return nil");
            },
        );
    }
}

/// The expression of the text of a header that `held` is the value of, and the package it needs; `place` is the field,
/// which a method takes as it is. None for a type no header is written from.
fn header_text(
    type_use: &TypeUse,
    held: &str,
    place: &str,
) -> Option<(String, Option<&'static str>)> {
    let TypeUse::Scalar(scalar) = type_use else {
        return None;
    };

    if is_nullable(type_use) {
        return None;
    }

    match scalar.r#type {
        ScalarType::String if scalar.format.as_deref() == Some(FORMAT_DATE_TIME) => {
            // As the JSON of a body writes it.
            Some((format!("{place}.Format(time.RFC3339Nano)"), None))
        }
        ScalarType::String => Some((held.to_owned(), None)),
        ScalarType::Integer => Some((
            format!("strconv.FormatInt({held}, 10)"),
            Some(TEXT_CONVERSION_PACKAGE),
        )),
        ScalarType::Boolean => Some((
            format!("strconv.FormatBool({held})"),
            Some(TEXT_CONVERSION_PACKAGE),
        )),
        ScalarType::Number | ScalarType::Unknown(_) => None,
    }
}

/// The unexported name of the method of `type_name`. One letter alone changes, so that two types never share it.
fn unexported(type_name: &str) -> String {
    let mut characters = type_name.chars();

    characters
        .next()
        .map(|first| first.to_ascii_lowercase())
        .into_iter()
        .chain(characters)
        .collect()
}
