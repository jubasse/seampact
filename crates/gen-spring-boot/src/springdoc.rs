//! The springdoc annotations of the endpoints interfaces, written when the entry switches the
//! `nativeDocs` artefact on.

use seampact_code_model::{
    Argument, Attribute, Expression, JAVA, JAVA_TYPES, TypeUse, named_argument, print_type_use,
    short_name_of, static_member,
};
use seampact_ir::{Operation, Response};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::java_declarations::{annotation, member_annotation};
use crate::java_file_names::JavaFileNames;
use crate::operation_types::OperationTypes;
use crate::springdoc_forms::SpringdocForms;

const SWAGGER_OPERATION: &str = "io.swagger.v3.oas.annotations.Operation";
const SWAGGER_PARAMETER: &str = "io.swagger.v3.oas.annotations.Parameter";
const SWAGGER_API_RESPONSE: &str = "io.swagger.v3.oas.annotations.responses.ApiResponse";
const SWAGGER_CONTENT: &str = "io.swagger.v3.oas.annotations.media.Content";
const SWAGGER_SCHEMA: &str = "io.swagger.v3.oas.annotations.media.Schema";
const SWAGGER_ARRAY_SCHEMA: &str = "io.swagger.v3.oas.annotations.media.ArraySchema";

/// The OpenAPI type of a table body, whose values the additional properties schema names.
const OBJECT_SCHEMA_TYPE: &str = "object";
const CLASS_LITERAL: &str = "class";
const NATIVE_DOCS_BODY_FORM: &str = "nativeDocs.body";
const JAVA_PRIMITIVES: [&str; 8] = [
    "boolean", "byte", "short", "int", "long", "float", "double", "char",
];

/// The springdoc annotations: `@Operation` with one `@ApiResponse` per declared success, and
/// `@Parameter(hidden = true)` on the handler's input.
#[derive(Debug, Clone, Copy, Default)]
pub struct Springdoc;

impl SpringdocForms for Springdoc {
    fn operation_annotation(
        &self,
        operation: &Operation,
        at: &IrLocation,
        operation_types: &OperationTypes<'_, '_>,
        names: &mut JavaFileNames<'_, '_>,
        refusals: &mut Refusals,
    ) -> Result<Attribute, TargetFailure> {
        let mut arguments = vec![named_argument(
            "operationId",
            Expression::StringLiteral(operation.id.as_str().to_owned()),
        )];

        if let Some(summary) = &operation.docs.summary {
            arguments.push(named_argument(
                "summary",
                Expression::StringLiteral(summary.clone()),
            ));
        }

        if let Some(description) = &operation.docs.description {
            arguments.push(named_argument(
                "description",
                Expression::StringLiteral(description.clone()),
            ));
        }

        if operation.deprecated.is_some() {
            arguments.push(named_argument("deprecated", Expression::Boolean(true)));
        }

        let mut responses: Vec<Attribute> = Vec::new();

        for (response_index, response) in distinct_status_responses(operation) {
            let mut scratch = names.clone();
            let body = operation_types.response_body(operation, response, &mut scratch)?;
            let Some(content) = springdoc_content(response, body.as_ref(), &scratch, names) else {
                refusals.waiting(
                    NATIVE_DOCS_BODY_FORM,
                    &format!(
                        "springdoc's schema of the response body '{}'",
                        body.as_ref().map_or_else(
                            || "null".to_owned(),
                            |body| qualified_type_text(body, &scratch)
                        )
                    ),
                    &at.below(&["responses", &response_index.to_string(), "body"]),
                    Delivery::Consumer,
                );

                continue;
            };

            responses.push(api_response(response, content, names));
        }

        arguments.extend(responses_argument(responses));

        Ok(annotation(&names.name(SWAGGER_OPERATION), arguments))
    }

    fn hidden_input_annotation(&self, names: &mut JavaFileNames<'_, '_>) -> Attribute {
        member_annotation(
            &names.name(SWAGGER_PARAMETER),
            "hidden",
            Expression::Boolean(true),
        )
    }
}

// The first response of each distinct status, with its index in the operation.
fn distinct_status_responses(operation: &Operation) -> Vec<(usize, &Response)> {
    let mut seen: Vec<i64> = Vec::new();
    let mut distinct = Vec::new();

    for (index, response) in operation.responses.iter().enumerate() {
        if seen.contains(&response.status) {
            continue;
        }

        seen.push(response.status);
        distinct.push((index, response));
    }

    distinct
}

fn api_response(
    response: &Response,
    content: Attribute,
    names: &mut JavaFileNames<'_, '_>,
) -> Attribute {
    let description = response
        .docs
        .as_ref()
        .and_then(|docs| docs.summary.as_ref().or(docs.description.as_ref()))
        .cloned()
        .unwrap_or_default();

    annotation(
        &names.name(SWAGGER_API_RESPONSE),
        vec![
            named_argument(
                "responseCode",
                Expression::StringLiteral(response.status.to_string()),
            ),
            named_argument("description", Expression::StringLiteral(description)),
            named_argument("content", Expression::Annotation(content)),
        ],
    )
}

// The `responses` member: nothing for none, the annotation alone for one, braces for several.
fn responses_argument(responses: Vec<Attribute>) -> Option<Argument> {
    match responses.as_slice() {
        [] => None,
        [only] => Some(named_argument(
            "responses",
            Expression::Annotation(only.clone()),
        )),
        _ => Some(named_argument(
            "responses",
            Expression::AnnotationArray(responses),
        )),
    }
}

// What springdoc's annotations name of a response body, with every class fully qualified.
enum BodySchema {
    // A class, or a body without a type: `@Schema(implementation = ...)`.
    Implementation(String),
    // A list of a class: `@ArraySchema`.
    Array(String),
    // A table of a class: `@Schema(type = "object", additionalPropertiesSchema = ...)`.
    Table(String),
}

// An empty `@Content` documents a response without a body; `None` when the annotations cannot
// name the body's type. The classes the annotations name are written through `names`, never
// those of the types the body drops (its annotations, a wrapper).
fn springdoc_content(
    response: &Response,
    body: Option<&TypeUse>,
    scratch: &JavaFileNames<'_, '_>,
    names: &mut JavaFileNames<'_, '_>,
) -> Option<Attribute> {
    let content_name = names.name(SWAGGER_CONTENT);
    let mut arguments: Vec<Argument> = Vec::new();

    let Some(body) = body else {
        return Some(annotation(&content_name, arguments));
    };

    if let Some(media) = &response.media {
        arguments.push(named_argument(
            "mediaType",
            Expression::StringLiteral(media.clone()),
        ));
    }

    let schema = body_schema(body, scratch)?;

    arguments.push(match schema {
        BodySchema::Implementation(class) => {
            named_argument("schema", implementation_schema(&class, names))
        }
        BodySchema::Array(class) => {
            let array_schema = annotation(
                &names.name(SWAGGER_ARRAY_SCHEMA),
                vec![named_argument(
                    "schema",
                    implementation_schema(&class, names),
                )],
            );

            named_argument("array", Expression::Annotation(array_schema))
        }
        BodySchema::Table(class) => {
            let values = class_literal(&class, names);
            let table_schema = annotation(
                &names.name(SWAGGER_SCHEMA),
                vec![
                    named_argument(
                        "type",
                        Expression::StringLiteral(OBJECT_SCHEMA_TYPE.to_owned()),
                    ),
                    named_argument("additionalPropertiesSchema", values),
                ],
            );

            named_argument("schema", Expression::Annotation(table_schema))
        }
    });

    Some(annotation(&content_name, arguments))
}

// The schema of `body`, typed through `scratch`, a copy of the file's names.
fn body_schema(body: &TypeUse, scratch: &JavaFileNames<'_, '_>) -> Option<BodySchema> {
    let TypeUse::Named {
        name,
        arguments: type_arguments,
    } = bare_type(body)
    else {
        return None;
    };

    if type_arguments.is_empty() {
        return named_class(name, scratch).map(BodySchema::Implementation);
    }

    let values = named_class(plain_name(type_arguments.last()?)?, scratch)?;
    let mut probe = scratch.clone();

    if is_class(name, JAVA_TYPES.list, &mut probe) {
        return Some(BodySchema::Array(values));
    }

    if is_class(name, JAVA_TYPES.map, &mut probe) {
        return Some(BodySchema::Table(values));
    }

    None
}

// The type as 1.x names it in a refusal: every class fully qualified, no annotation.
fn qualified_type_text(type_use: &TypeUse, scratch: &JavaFileNames<'_, '_>) -> String {
    match bare_type(type_use) {
        TypeUse::Named { name, arguments } if arguments.is_empty() => scratch.qualified_class(name),
        TypeUse::Named { name, arguments } => {
            let arguments: Vec<String> = arguments
                .iter()
                .map(|argument| qualified_type_text(argument, scratch))
                .collect();

            format!(
                "{}<{}>",
                scratch.qualified_class(name),
                arguments.join(", ")
            )
        }
        bare
        @ (TypeUse::Nullable(_) | TypeUse::Annotated { .. } | TypeUse::WithMetadata { .. }) => {
            print_type_use(bare, &JAVA)
        }
    }
}

// The written name of a type with no type argument.
fn plain_name(type_use: &TypeUse) -> Option<&str> {
    match bare_type(type_use) {
        TypeUse::Named { name, arguments } if arguments.is_empty() => Some(name),
        TypeUse::Named { .. }
        | TypeUse::Nullable(_)
        | TypeUse::Annotated { .. }
        | TypeUse::WithMetadata { .. } => None,
    }
}

// The qualified class a written name stands for; `None` for a primitive.
fn named_class(written: &str, scratch: &JavaFileNames<'_, '_>) -> Option<String> {
    if is_primitive(written) {
        return None;
    }

    Some(scratch.qualified_class(written))
}

// `Class.class`, the class written through `names`; a name with no package, `String`, as it is.
fn class_literal(class: &str, names: &mut JavaFileNames<'_, '_>) -> Expression {
    let written = if class.contains('.') {
        names.name(class)
    } else {
        class.to_owned()
    };

    static_member(&written, CLASS_LITERAL)
}

fn implementation_schema(class: &str, names: &mut JavaFileNames<'_, '_>) -> Expression {
    let literal = class_literal(class, names);

    Expression::Annotation(annotation(
        &names.name(SWAGGER_SCHEMA),
        vec![named_argument("implementation", literal)],
    ))
}

// The type without its annotations; a nullable Java type is the type itself.
fn bare_type(type_use: &TypeUse) -> &TypeUse {
    match type_use {
        TypeUse::Annotated { inner, .. } | TypeUse::Nullable(inner) => bare_type(inner),
        TypeUse::Named { .. } | TypeUse::WithMetadata { .. } => type_use,
    }
}

fn is_primitive(written: &str) -> bool {
    JAVA_PRIMITIVES.contains(&written)
}

// Whether `written` is how this file writes the class `qualified`: its short name when it was
// imported, else the qualified name.
fn is_class(written: &str, qualified: &str, names: &mut JavaFileNames<'_, '_>) -> bool {
    written == qualified
        || (written == short_name_of(&JAVA, qualified) && names.name(qualified) == written)
}
