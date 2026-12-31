//! The request of an operation: its path, how each of its parameters decodes, and its body.

use seampact_ir::{Operation, Param, QueryWireKind, ScalarType, TypeUse};
use seampact_plan::routes::{
    RefusedSegment, RouterSyntax, encoded_segment_refusals, refuse_router_segments,
};
use seampact_plan::server_forms::{Delivery, placeholder_wire_name};
use seampact_plan::{
    JSON_MEDIA_TYPE, QueryListWire, query_list_wire_of, refusal_code, refuse_brackets_query_list,
};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use super::templates::text_value;
use super::{Addition, ContractModule, Table};
use crate::rust_expression::Expression;

/// What a path cannot hold as text: a parameter's braces, or what ends a path.
const PATH_SYNTAX: [char; 4] = ['{', '}', '?', '#'];
const FORM_STYLE: &str = "form";
const TEXT_DECODING: &str = "ScalarDecoding::Text";
const NUMBER_DECODING: &str = "ScalarDecoding::Number";
const BOOLEAN_DECODING: &str = "ScalarDecoding::Boolean";

/// A segment that mixes a parameter and text has no form in the runtime.
const PATH_FORMS: RouterSyntax = RouterSyntax {
    refused_segments: &[RefusedSegment::Mixed],
};

impl ContractModule<'_> {
    /// Refuses the path segments no request can be matched with.
    pub(super) fn refuse_segments(&mut self) {
        for (index, operation) in self.ir.operations.iter().enumerate() {
            let at = IrLocation::operation_location(index, operation.id.clone()).below(&["path"]);
            let syntax_segment = operation
                .path
                .split('/')
                .find(|segment| !segment.contains('{') && segment.contains(PATH_SYNTAX))
                .or_else(|| {
                    operation
                        .path
                        .split('/')
                        .find(|segment| segment.contains('{') && !segment.contains('}'))
                });

            if let Some(segment) = syntax_segment {
                self.refusals.waiting(
                    "path.segment.literal",
                    &format!(
                        "The static path segment '{segment}', which holds '{{', '}}', '?' or '#'"
                    ),
                    &at,
                    Delivery::Consumer,
                );
            }
        }

        let mixed = refuse_router_segments(self.ir, &PATH_FORMS);

        self.refusals.add_at_free_places(mixed);
        self.refusals
            .add_at_free_places(encoded_segment_refusals(self.ir));
    }

    /// Writes how the request of `operation` is read.
    pub(super) fn request(&mut self, operation: &Operation, prefix: &str, at: &IrLocation) {
        let path = self.path_template(operation, at);
        let query: Vec<Expression> = operation
            .params
            .query
            .iter()
            .enumerate()
            .map(|(index, param)| {
                self.query_rule(param, &at.below(&["params"]).below_index("query", index))
            })
            .collect();
        let headers: Vec<Expression> = operation
            .params
            .header
            .iter()
            .map(|param| {
                rule(
                    &param.name.to_lowercase(),
                    one(scalar_decoding(&param.r#type)),
                )
            })
            .collect();
        let mut additions = Vec::new();

        if !query.is_empty() {
            additions.push(Addition {
                method: "with_query",
                argument: Expression::borrowed_array(query),
            });
        }

        if !headers.is_empty() {
            additions.push(Addition {
                method: "with_headers",
                argument: Expression::borrowed_array(headers),
            });
        }

        if let Some(body) = self.body(operation, at) {
            additions.push(Addition {
                method: "with_body",
                argument: body,
            });
        }

        self.table(&Table {
            name: format!("{prefix}_REQUEST"),
            type_name: "RequestContract",
            variable: "request",
            value: Expression::call("RequestContract::new", vec![path]),
            additions,
        });
    }

    fn path_template(&mut self, operation: &Operation, at: &IrLocation) -> Expression {
        let path = format!("{}{}", self.mount, operation.path);
        let below_root = path.strip_prefix('/').unwrap_or(&path);
        let mut segments = Vec::new();

        if !below_root.is_empty() {
            for segment in below_root.split('/') {
                segments.extend(self.path_segment(segment, operation, at));
            }
        }

        Expression::call(
            "PathTemplate::new",
            vec![Expression::borrowed_array(segments)],
        )
    }

    fn path_segment(
        &mut self,
        segment: &str,
        operation: &Operation,
        at: &IrLocation,
    ) -> Option<Expression> {
        let Some(name) = placeholder_wire_name(segment) else {
            return Some(Expression::call(
                "PathSegment::Literal",
                vec![text_value(segment)],
            ));
        };
        let Some(param) = operation
            .params
            .path
            .iter()
            .find(|param| param.name == name)
        else {
            self.refusals.inconsistent(
                refusal_code::PATH_PARAM_MISSING,
                &format!("The path placeholder '{{{name}}}' names no path parameter"),
                &at.below(&["path"]),
            );

            return None;
        };
        let parameter = rule(&param.name, one(scalar_decoding(&param.r#type)));

        Some(Expression::call("PathSegment::Parameter", vec![parameter]))
    }

    /// How the query parameter `param`, found at `at`, is read.
    fn query_rule(&mut self, param: &Param, at: &IrLocation) -> Expression {
        let Some(wire) = &param.wire else {
            return rule(&param.name, one(scalar_decoding(&param.r#type)));
        };
        let wire_at = at.below(&["wire"]);
        let is_list = wire.kind == QueryWireKind::List;

        if is_list && wire.brackets {
            self.refusals
                .add_at_free_places(vec![refuse_brackets_query_list(&wire_at)]);
        } else if wire.style.as_str() != FORM_STYLE {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::QueryWire,
                    &format!("The query wire form of '{}'", param.name),
                    &wire_at,
                )]);
        }

        let decoding = match &wire.kind {
            QueryWireKind::List => {
                let items = match &param.r#type {
                    TypeUse::Array(array) => scalar_decoding(&array.items),
                    _ => TEXT_DECODING,
                };
                let list = match query_list_wire_of(wire) {
                    QueryListWire::RepeatedList => "WireDecoding::RepeatedList",
                    QueryListWire::List => "WireDecoding::CommaList",
                };

                Expression::call(list, vec![Expression::text(items)])
            }
            QueryWireKind::Number => one(NUMBER_DECODING),
            QueryWireKind::Boolean => one(BOOLEAN_DECODING),
            _ => one(TEXT_DECODING),
        };

        rule(&param.name, decoding)
    }

    fn body(&mut self, operation: &Operation, at: &IrLocation) -> Option<Expression> {
        let input = operation.input.as_ref()?;
        let media = input.media.as_str();

        if media != JSON_MEDIA_TYPE {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::InputMedia,
                    &format!("A '{media}' request body"),
                    &at.below(&["input", "media"]),
                )]);
        }

        let raw_body = if input.raw_body {
            "RawBody::Kept"
        } else {
            "RawBody::Dropped"
        };

        Some(Expression::call(
            "BodyContract::new",
            vec![
                text_value(media),
                Expression::text(input.body_limit_bytes.to_string()),
                Expression::text(raw_body),
            ],
        ))
    }
}

/// Whether a value of `type_use` is one text, sent as it is.
#[must_use]
pub fn is_one_text(type_use: &TypeUse) -> bool {
    match type_use {
        TypeUse::Scalar(scalar) => scalar.r#type == ScalarType::String,
        TypeUse::Enum(_) => true,
        _ => false,
    }
}

/// A type that is not a scalar stays text, which the validation reads.
fn scalar_decoding(type_use: &TypeUse) -> &'static str {
    let TypeUse::Scalar(scalar) = type_use else {
        return TEXT_DECODING;
    };

    match scalar.r#type {
        ScalarType::Integer | ScalarType::Number => NUMBER_DECODING,
        ScalarType::Boolean => BOOLEAN_DECODING,
        ScalarType::String | ScalarType::Unknown(_) => TEXT_DECODING,
    }
}

fn one(decoding: &str) -> Expression {
    Expression::call("WireDecoding::One", vec![Expression::text(decoding)])
}

fn rule(name: &str, decoding: Expression) -> Expression {
    Expression::call("ParameterRule::new", vec![text_value(name), decoding])
}
