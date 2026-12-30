//! The request of an operation: its path template, its declared parameters and its body.

use std::fmt::Write;

use indexmap::IndexSet;
use seampact_ir::{Operation, Param, QueryWireKind, ScalarType, TypeUse};
use seampact_plan::server_forms::param_location;
use seampact_plan::{QueryListWire, query_list_wire_of, refuse_brackets_query_list};
use seampact_target::IrLocation;

use super::ContractTables;
use crate::go_literal::string_literal;
use crate::go_value::{keyed_value, one_line_value, one_per_line};

/// Where a request holds a parameter, which tells how it writes its name and a list.
#[derive(Clone, Copy)]
enum ParameterPlace {
    Path,
    Query,
    Header,
}

impl ContractTables<'_, '_> {
    /// The request of `operation`; `read_headers` are the headers its other contracts read, which it may not declare.
    pub(super) fn request(
        &mut self,
        operation: &Operation,
        read_headers: &[&str],
        at: &IrLocation,
    ) -> String {
        let path = format!("{}{}", self.mount, operation.path);
        let params_at = at.below(&["params"]);
        let mut entries = vec![(
            "Template".to_owned(),
            string_literal(&percent_encoded_template(&path)),
        )];
        let parts = [
            ("Path", ParameterPlace::Path, &operation.params.path, "path"),
            (
                "Query",
                ParameterPlace::Query,
                &operation.params.query,
                "query",
            ),
            (
                "Headers",
                ParameterPlace::Header,
                &operation.params.header,
                "header",
            ),
        ];

        for (field, place, declared, part) in parts {
            let part_at = params_at.below(&[part]);
            let mut parameters: Vec<String> = declared
                .iter()
                .map(|param| {
                    let at = param_location(declared, param, &part_at);

                    self.parameter(param, place, &at)
                })
                .collect();

            if matches!(place, ParameterPlace::Header) {
                parameters.extend(undeclared_headers(declared, read_headers));
            }

            if parameters.is_empty() {
                continue;
            }

            entries.push((
                field.to_owned(),
                one_per_line("[]seampact.Parameter{", &parameters, "}"),
            ));
        }

        // A media type no server reads is refused where the checks of the body are written.
        if let Some(input) = &operation.input {
            let mut body = vec![
                (
                    "Media".to_owned(),
                    string_literal(&input.media.as_str().to_ascii_lowercase()),
                ),
                ("LimitBytes".to_owned(), input.body_limit_bytes.to_string()),
            ];

            if input.raw_body {
                body.push(("KeepRaw".to_owned(), "true".to_owned()));
            }

            entries.push((
                "Body".to_owned(),
                keyed_value("&seampact.BodyContract", &body),
            ));
        }

        keyed_value("seampact.RequestContract", &entries)
    }

    fn parameter(&mut self, param: &Param, place: ParameterPlace, at: &IrLocation) -> String {
        let name = match place {
            ParameterPlace::Header => param.name.to_ascii_lowercase(),
            ParameterPlace::Path | ParameterPlace::Query => param.name.clone(),
        };
        let mut entries = vec![("Name".to_owned(), string_literal(&name))];
        let (value, is_list) = match &param.r#type {
            TypeUse::Array(array) => (array.items.as_ref(), true),
            other => (other, false),
        };

        if let TypeUse::Scalar(scalar) = value {
            let form = match scalar.r#type {
                ScalarType::Integer | ScalarType::Number => Some("seampact.ScalarNumber"),
                ScalarType::Boolean => Some("seampact.ScalarBoolean"),
                // A type this revision does not know is refused where the checks are written.
                ScalarType::String | ScalarType::Unknown(_) => None,
            };

            if let Some(form) = form {
                entries.push(("Scalar".to_owned(), form.to_owned()));
            }
        }

        if is_list {
            let form = match place {
                ParameterPlace::Query => self.query_list_form(param, at),
                ParameterPlace::Path | ParameterPlace::Header => "seampact.CommaList",
            };

            entries.push(("List".to_owned(), form.to_owned()));
        }

        one_line_value("", &entries)
    }

    fn query_list_form(&mut self, param: &Param, at: &IrLocation) -> &'static str {
        let Some(wire) = &param.wire else {
            return "seampact.RepeatedList";
        };

        if wire.kind == QueryWireKind::List && wire.brackets {
            self.refusals
                .add_at_free_places(vec![refuse_brackets_query_list(&at.below(&["wire"]))]);
        }

        match query_list_wire_of(wire) {
            QueryListWire::RepeatedList => "seampact.RepeatedList",
            QueryListWire::List => "seampact.CommaList",
        }
    }
}

/// The parameters of the headers of `read_headers` that no parameter of `declared` names, each one text.
fn undeclared_headers(declared: &[Param], read_headers: &[&str]) -> Vec<String> {
    let mut added: IndexSet<&str> = read_headers.iter().copied().collect();

    added.retain(|header| {
        !declared
            .iter()
            .any(|param| param.name.eq_ignore_ascii_case(header))
    });

    added
        .into_iter()
        .map(|header| one_line_value("", &[("Name".to_owned(), string_literal(header))]))
        .collect()
}

/// `path` with its texts as a client sends them; a `{name}` placeholder is left as it is.
pub(super) fn percent_encoded_template(path: &str) -> String {
    let mut written = String::with_capacity(path.len());
    let mut rest = path;

    while let Some((text, placeholder_on)) = rest.split_once('{') {
        let Some((name, after)) = placeholder_on.split_once('}') else {
            break;
        };

        push_percent_encoded(&mut written, text);
        written.push('{');
        written.push_str(name);
        written.push('}');
        rest = after;
    }

    push_percent_encoded(&mut written, rest);

    written
}

fn push_percent_encoded(written: &mut String, text: &str) {
    for byte in text.bytes() {
        if byte.is_ascii_graphic() && !b"\"<>^`\\{}|[]".contains(&byte) {
            written.push(char::from(byte));
        } else {
            // Writing to a String cannot fail.
            let _ = write!(written, "%{byte:02X}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_a_client_encodes_is_written_encoded_around_the_placeholders() {
        assert_eq!(
            percent_encoded_template("/a b/{a b}:é|/x"),
            "/a%20b/{a b}:%C3%A9%7C/x"
        );
    }
}
