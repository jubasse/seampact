//! The successes of an operation: a sealed interface, and the struct of each status that turns itself into a reply.

use seampact_code_model::{
    is_nullable, output_rights, refuse_open_variant, refuse_unheld_rights, rights_of_response,
};
use seampact_ir::{Operation, Response, ResponseHeader, ResponseShape, ScalarType, TypeUse};
use seampact_plan::server_forms::{
    FORMAT_DATE_TIME, refuse_header_type, refuse_missing_body, refuse_server_header,
    refuse_unwritten_media, refuse_unwritten_shape,
};
use seampact_target::{IrLocation, TargetFailure};

use super::OperationsModule;
use super::derived_headers::links_to_successor;
use super::pages::{ITEMS_FIELD, PageFact};
use crate::doc_comment::declaration_comment;
use crate::go_literal::string_literal;
use crate::go_types::RUNTIME_PACKAGE;
use crate::go_value::one_line_value;
use crate::go_writer::GoWriter;
use crate::operation_names::{BODY_FIELD, OperationNames, ResponseNames};
use crate::struct_member::StructMember;
use crate::value_walk::{Place, VALUE};

const HTTP_PACKAGE: &str = "net/http";
const TEXT_CONVERSION_PACKAGE: &str = "strconv";
/// The receiver of each method of a response.
pub(super) const RESPONSE: &str = "r";
const RETURN_TYPES: &str = "(seampact.Reply, error)";
/// The variable of the JSON the members a caller may not see are removed from.
const RESTRICTED_BODY: &str = "body";

/// The unexported methods of the sealed interface of one operation.
#[derive(Clone, Copy)]
struct ResultMethods<'text> {
    /// The signature of the one that gives the reply.
    reply: &'text str,
    /// The struct of the page and the name of the method that gives its facts; none without a page.
    page: Option<(&'text str, &'text str)>,
}

/// What a method gives its reply as the body.
enum SentBody<'run> {
    Nothing,
    /// The expression of what the handler returns.
    Handler(String),
    /// The body the runtime function `constructor` makes of `answered`, the expression of what the handler returns. Its
    /// field pointers start at `schema`.
    Restricted {
        constructor: &'static str,
        schema: &'run str,
        answered: String,
    },
}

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
    Page,
}

impl<'run> OperationsModule<'_, 'run> {
    pub(super) fn results(
        &mut self,
        operation: &'run Operation,
        names: &'run OperationNames,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let result = &names.result;
        let parameter = if links_to_successor(operation) {
            "x *seampact.Exchange"
        } else {
            ""
        };
        let method = format!("{}({parameter})", result_method(result));

        refuse_unheld_rights(operation, at, self.refusals);

        for (index, field_right) in output_rights(operation) {
            let at = at.below_index("fieldRights", index);

            refuse_open_variant(self.ir, operation, field_right, &at, self.refusals);
        }

        self.imports.module(RUNTIME_PACKAGE);
        self.writer.blank_line();
        self.writer.line(&format!(
            "// {result} is a success of {}: one of the responses below.",
            operation.id
        ));
        let facts_method = names.page.as_ref().map(|_| page_facts_method(result));

        self.writer
            .block(&format!("type {result} interface"), |body| {
                body.line(&format!("{method} {RETURN_TYPES}"));

                if let Some(facts_method) = &facts_method {
                    body.line(&format!("{facts_method}() *seampact.PageFacts"));
                }
            });

        for (index, response) in operation.responses.iter().enumerate() {
            // The boundary answers a status that has no name.
            if let Some(response_names) = names.responses.get(&response.status) {
                let response_at = at.below_index("responses", index);

                let methods = ResultMethods {
                    reply: &method,
                    page: names.page.as_deref().zip(facts_method.as_deref()),
                };

                self.response(operation, response, response_names, methods, &response_at)?;
            }
        }

        Ok(())
    }

    fn response(
        &mut self,
        operation: &Operation,
        response: &'run Response,
        names: &ResponseNames,
        methods: ResultMethods<'_>,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let body = self.reply_body(operation, response, at);
        let mut page_facts: Option<Vec<PageFact>> = None;
        let mut members = Vec::with_capacity(names.headers.len() + 1);

        if let Some(ReplyBody { item, holds }) = body {
            let item_type =
                self.types
                    .type_text(item, &at.below(&["body"]), &mut self.imports, self.refusals);
            let type_text = match holds {
                Holds::Item => Some(item_type),
                Holds::List => Some(format!("[]{item_type}")),
                Holds::Table => Some(format!("map[string]{item_type}")),
                // A name that is missing was refused with the names.
                Holds::Page => methods.page.and_then(|(page, _)| {
                    page_facts = self.page_struct(operation, page, item, &item_type, at);
                    page_facts.as_ref().map(|_| page.to_owned())
                }),
            };

            if let Some(type_text) = type_text {
                members.push(StructMember::holding(
                    BODY_FIELD,
                    type_text,
                    item,
                    &self.sensitive,
                ));
            }
        }

        let mut written_headers = GoWriter::new();

        for (index, header) in response.headers.iter().enumerate() {
            if let Some(field) = names.headers.get(&header.name) {
                let header_at = at.below_index("headers", index);

                refuse_server_header(response, header, &header_at, self.refusals);
                members.extend(self.header(header, field, &header_at, &mut written_headers));
            }
        }

        self.write_derived_headers(operation, response, at, &mut written_headers)?;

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
            methods.reply,
            status,
            &sent_body(operation, response, body),
            &headers,
            !checks.is_empty(),
        );

        if let Some((_, facts_method)) = methods.page {
            let body = format!("{RESPONSE}.{BODY_FIELD}");

            self.facts_method(type_name, facts_method, &body, page_facts.as_deref());
        }

        if !checks.is_empty() {
            self.check_method(type_name, &checks);
        }

        Ok(())
    }

    /// What `response` holds; none for an empty one, and for a form that is refused.
    fn reply_body(
        &mut self,
        operation: &Operation,
        response: &'run Response,
        at: &IrLocation,
    ) -> Option<ReplyBody<'run>> {
        let holds = match &response.shape {
            ResponseShape::Empty => return None,
            ResponseShape::Item => Holds::Item,
            ResponseShape::List => Holds::List,
            ResponseShape::Table => Holds::Table,
            ResponseShape::Page => {
                if !self.is_written_page(operation, response, at) {
                    return None;
                }

                Holds::Page
            }
            ResponseShape::Binary | ResponseShape::Redirect | ResponseShape::Unknown(_) => {
                refuse_unwritten_shape(response, at, self.refusals);

                return None;
            }
        };
        let Some(item) = &response.body else {
            refuse_missing_body(response, at, self.refusals);

            return None;
        };
        refuse_unwritten_media(response, at, self.refusals);

        Some(ReplyBody { item, holds })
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
            refuse_header_type(header, at, self.refusals);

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
        let mut member = StructMember::holding(field, type_text, &header.r#type, &self.sensitive);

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
            Holds::Page => {
                let items = Place::new(&format!("{}.{ITEMS_FIELD}", place.text()));
                let context = format!("the items of the {status} of {} at #", operation.id);

                self.checks
                    .check_items(&items, item, &context, &mut self.imports, &mut statements);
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
        sent: &SentBody<'_>,
        headers: &str,
        is_checked: bool,
    ) {
        let mut entries = vec![("Status".to_owned(), status.to_string())];

        if !headers.is_empty() {
            entries.push(("Header".to_owned(), "header".to_owned()));
        }

        match sent {
            SentBody::Nothing => {}
            SentBody::Handler(answered) => {
                entries.push(("Body".to_owned(), answered.clone()));
            }
            SentBody::Restricted { .. } => {
                entries.push(("Body".to_owned(), RESTRICTED_BODY.to_owned()));
            }
        }

        let reply = one_line_value("seampact.Reply", &entries);
        let is_restricted = matches!(sent, SentBody::Restricted { .. });
        let error = if is_checked && !is_restricted {
            format!("{RESPONSE}.check()")
        } else {
            "nil".to_owned()
        };
        let receiver =
            if !matches!(sent, SentBody::Nothing) || headers.contains(&format!("{RESPONSE}.")) {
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

                if let SentBody::Restricted {
                    constructor,
                    schema,
                    answered,
                } = sent
                {
                    let restricted = format!(
                        "seampact.{constructor}({}, {answered})",
                        string_literal(schema)
                    );

                    write_restricted_body(&restricted, is_checked, body);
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

fn sent_body<'run>(
    operation: &'run Operation,
    response: &Response,
    body: Option<ReplyBody<'_>>,
) -> SentBody<'run> {
    let Some(body) = body else {
        return SentBody::Nothing;
    };
    let answered = match body.holds {
        Holds::Page => format!("{RESPONSE}.{BODY_FIELD}.{ITEMS_FIELD}"),
        Holds::Item | Holds::List | Holds::Table => format!("{RESPONSE}.{BODY_FIELD}"),
    };
    let Some(field_right) = rights_of_response(operation, response).next() else {
        return SentBody::Handler(answered);
    };

    SentBody::Restricted {
        constructor: match body.holds {
            Holds::Item | Holds::List | Holds::Page => "NewRestrictedBody",
            Holds::Table => "NewRestrictedTable",
        },
        schema: field_right.schema.as_str(),
        answered,
    }
}

/// Writes the variable of the `restricted` body, once the contract allows the one of the handler.
fn write_restricted_body(restricted: &str, is_checked: bool, method: &mut GoWriter) {
    let give_up = |failed: &mut GoWriter| {
        failed.line("return seampact.Reply{}, err");
    };

    if is_checked {
        method.block(
            &format!("if err := {RESPONSE}.check(); err != nil"),
            give_up,
        );
        method.blank_line();
    }

    method.line(&format!("{RESTRICTED_BODY}, err := {restricted}"));
    method.block("if err != nil", give_up);
    method.blank_line();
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

/// The unexported method that gives the facts of the page of a success of the type `result`, nil for one that is no page.
pub(crate) fn page_facts_method(result: &str) -> String {
    format!("{}Facts", result_method(result))
}

/// The unexported method that turns a success of the type `result` into a reply. One letter alone changes, so that two
/// types never share it.
pub(crate) fn result_method(result: &str) -> String {
    let mut characters = result.chars();

    characters
        .next()
        .map(|first| first.to_ascii_lowercase())
        .into_iter()
        .chain(characters)
        .collect()
}
