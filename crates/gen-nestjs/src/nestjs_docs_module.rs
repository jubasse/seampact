//! The `nestjs-docs` module of one api: per operation the decorators that give `@nestjs/swagger`
//! seampact's operation object, and the components the app passes to `createDocument`, checked in
//! the document it returns. Operation objects are copied from the api's OpenAPI document, never
//! re-derived.

use seampact_family_node_server::contract_document_import;
use seampact_target::ImportSpecifierStyle;
use std::collections::HashSet;

use seampact_diagnostics::InternalError;
use seampact_family_node_server::NativeDocsContract;
use seampact_family_typescript::string_literal;
use seampact_ir::{ContractIr, OperationId};
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_target::{Refusal, TargetFailure};

use crate::refusal_code;

/// The module name of the api's docs module, re-exported by the index.
pub const NESTJS_DOCS_MODULE: &str = "nestjs-docs";

const RESPONSES_MEMBER: &str = "responses";
const PARAMETERS_MEMBER: &str = "parameters";
const REQUEST_BODY_MEMBER: &str = "requestBody";
const CONTENT_MEMBER: &str = "content";
const SCHEMA_MEMBER: &str = "schema";

/// What `ApiBody` and `ApiConsumes` are given for a request body.
struct RequestBodyDocs {
    media: Vec<String>,
    options: JsonObject,
}

fn record_of(value: Option<&JsonValue>) -> Option<&JsonObject> {
    match value {
        Some(JsonValue::Object(members)) => Some(members),
        _ => None,
    }
}

/// `@nestjs/swagger` gives every media type of a request body the one schema its `ApiBody` holds.
fn request_body_of(
    operation_id: &OperationId,
    request_body: Option<&JsonValue>,
    refusals: &mut Vec<Refusal>,
) -> Option<RequestBodyDocs> {
    let request_body = record_of(request_body)?;
    let content = record_of(request_body.get(CONTENT_MEMBER));
    let media: Vec<String> = content
        .map(|entries| entries.keys().cloned().collect())
        .unwrap_or_default();
    let schemas: HashSet<Option<String>> = content
        .map(|entries| {
            entries
                .values()
                .map(|entry| {
                    record_of(Some(entry))
                        .and_then(|entry| entry.get(SCHEMA_MEMBER))
                        .map(stringify_json)
                })
                .collect()
        })
        .unwrap_or_default();

    if schemas.len() > 1 {
        refusals.push(
            Refusal::new(
                refusal_code::NATIVE_DOCS_REQUEST_BODY_MEDIA_UNSUPPORTED,
                format!(
                    "The request body of '{operation_id}' has media types with different schemas, and `@nestjs/swagger` gives one schema to all the media types of a body."
                ),
                "Give the body one schema for every media type, or turn `nativeDocs` off for this api.",
            )
            .with_operation(Some(operation_id.clone())),
        );
    }

    let first_entry = media
        .first()
        .and_then(|first_media| content.and_then(|entries| entries.get(first_media)));
    let schema = record_of(first_entry).and_then(|entry| entry.get(SCHEMA_MEMBER));
    let mut options = JsonObject::new();

    for (key, value) in request_body
        .iter()
        .filter(|(key, _)| key.as_str() != CONTENT_MEMBER)
    {
        options.insert(key.clone(), value.clone());
    }

    if let Some(schema) = schema {
        options.insert(SCHEMA_MEMBER.to_owned(), schema.clone());
    }

    Some(RequestBodyDocs { media, options })
}

/// The module after its components: the functions that give `@nestjs/swagger` the operation
/// objects and check the components.
const DOCS_MODULE_TAIL: [&str; 79] = [
    "",
    "function contractDocs(operationId: string): MethodDecorator {",
    "  const text = OPERATION_DOCS[operationId];",
    "",
    "  if (text === undefined) throw new Error(`seampact: api '${API_ID}' has no documented operation '${operationId}'.`);",
    "",
    "  const { operation, parameters, body, responses }: ContractOperationDocs = JSON.parse(text);",
    "",
    "  return applyDecorators(",
    "    ApiOperation(operation),",
    "    // `ApiParam` keeps the `in` it is given, so it writes every location verbatim.",
    "    ...parameters.map((parameter) => ApiParam(parameter)),",
    "    ...(body === undefined ? [] : [ApiConsumes(...body.media), ApiBody(body.options)]),",
    "    ...Object.entries(responses).map(([status, response]) => ApiResponse({ status: Number(status), ...response })),",
    "  );",
    "}",
    "",
    "/** The operation decorator with the decorators that describe the operation to `@nestjs/swagger` applied after it. */",
    "export function documentedOperation<Operation extends () => MethodDecorator>(operation: Operation, operationId: string): Operation {",
    "  return Object.assign(() => applyDecorators(operation(), contractDocs(operationId)), operation);",
    "}",
    "",
    "/**",
    " * Adds the api's components (schemas, security schemes) to the config given to `SwaggerModule.createDocument`,",
    " * which must say `openapi: '3.1.0'`; call it once per api of the app. A component the config already holds with",
    " * another value throws.",
    " */",
    "export function withContractComponents<Config extends { openapi?: string; components?: object }>(config: Config): Config {",
    "  assertOpenApi31(config.openapi, API_ID);",
    "",
    "  const held: ComponentSections = Object.fromEntries(Object.entries(config.components ?? {}));",
    "",
    "  return { ...config, components: mergeComponents(held, CONTRACT_COMPONENTS, API_ID) };",
    "}",
    "",
    "/**",
    " * Call it on the document `SwaggerModule.createDocument` returns: `createDocument` lets a schema it scans from a",
    " * class of the app replace a config component of the same name, so a class named like a contract schema would",
    " * silently change what the operations `$ref`. Throws naming both. Contract routes read their input through",
    " * `.input()` only: a `@Param()` or `@Query()` DTO beside it makes Nest document its own parameters as well.",
    " */",
    "export function assertContractComponents(document: { components?: object }): void {",
    "  assertComponentsHeld(document, CONTRACT_COMPONENTS, API_ID);",
    "}",
    "",
    "// No version, or the one `DocumentBuilder` writes unless the app sets another: no choice of the app's.",
    r#"const UNSET_OPENAPI: readonly (string | undefined)[] = [undefined, "3.0.0"];"#,
    r#"const CONTRACT_OPENAPI = "3.1.0";"#,
    "",
    "/**",
    " * `SwaggerModule.createDocument` with the api's components added to the config and checked in the finished",
    " * document: `withContractComponents` and `assertContractComponents` in one call. It writes `openapi: '3.1.0'`",
    " * over `DocumentBuilder`'s default and `autoTagControllers: false`, and throws on another explicit value of either.",
    " * An app that serves several apis chains each api's `withContractComponents` and calls each",
    " * `assertContractComponents` instead.",
    " */",
    "export function createContractDocument(",
    "  app: Parameters<typeof SwaggerModule.createDocument>[0],",
    "  config: Parameters<typeof SwaggerModule.createDocument>[1],",
    "  options?: Parameters<typeof SwaggerModule.createDocument>[2],",
    "): ReturnType<typeof SwaggerModule.createDocument> {",
    "  if (options?.autoTagControllers === true) {",
    "    throw new Error(",
    "      `seampact: createContractDocument of api '${API_ID}' got autoTagControllers: true, which tags every contract operation with its controller's name beside the contract's tags. Remove the option; createContractDocument sets it to false.`,",
    "    );",
    "  }",
    "",
    "  const openapi = UNSET_OPENAPI.includes(config.openapi) ? CONTRACT_OPENAPI : config.openapi;",
    "  const document = SwaggerModule.createDocument(",
    "    app,",
    "    withContractComponents({ ...config, openapi }),",
    "    { ...options, autoTagControllers: false },",
    "  );",
    "",
    "  assertContractComponents(document);",
    "",
    "  return document;",
    "}",
    "",
];

/// The source of the `nestjs-docs` module; pushes the refusals of the request bodies.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation the document does not describe.
pub fn nestjs_docs_module_source(
    ir: &ContractIr,
    contract: &NativeDocsContract<'_>,
    style: ImportSpecifierStyle,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let mut operations: Vec<String> = Vec::new();

    for operation in &ir.operations {
        let Some(documented) = contract.operations.get(operation.id.as_str()) else {
            return Err(InternalError::new(format!(
                "The reader passed no document for operation '{}'.",
                operation.id
            ))
            .into());
        };
        let mut rest = JsonObject::new();

        for (key, value) in documented.operation.iter().filter(|(key, _)| {
            ![RESPONSES_MEMBER, PARAMETERS_MEMBER, REQUEST_BODY_MEMBER].contains(&key.as_str())
        }) {
            rest.insert(key.clone(), value.clone());
        }

        let body = request_body_of(
            &operation.id,
            documented.operation.get(REQUEST_BODY_MEMBER),
            refusals,
        );
        let parameters = match documented.operation.get(PARAMETERS_MEMBER) {
            None | Some(JsonValue::Null) => JsonValue::Array(Vec::new()),
            Some(parameters) => parameters.clone(),
        };
        let mut docs = JsonObject::new();

        docs.insert("operation".to_owned(), JsonValue::Object(rest));
        docs.insert("parameters".to_owned(), parameters);

        if let Some(body) = body {
            docs.insert(
                "body".to_owned(),
                JsonValue::object([
                    (
                        "media",
                        JsonValue::Array(
                            body.media
                                .iter()
                                .map(|name| JsonValue::text(name))
                                .collect(),
                        ),
                    ),
                    ("options", JsonValue::Object(body.options)),
                ]),
            );
        }

        if let Some(responses) = documented.operation.get(RESPONSES_MEMBER) {
            docs.insert("responses".to_owned(), responses.clone());
        }

        operations.push(format!(
            "{}: {},",
            string_literal(operation.id.as_str()),
            string_literal(&stringify_json(&JsonValue::Object(docs)))
        ));
    }

    let components_json =
        stringify_json(&JsonValue::Object(contract.components.clone().into_owned()));
    let mut lines = vec![
        r#"import { applyDecorators } from "@nestjs/common";"#.to_owned(),
        "import {".to_owned(),
        "  ApiBody,".to_owned(),
        "  ApiConsumes,".to_owned(),
        "  ApiOperation,".to_owned(),
        "  type ApiOperationOptions,".to_owned(),
        "  ApiParam,".to_owned(),
        "  type ApiParamOptions,".to_owned(),
        "  ApiResponse,".to_owned(),
        "  type ApiResponseOptions,".to_owned(),
        "  SwaggerModule,".to_owned(),
        r#"} from "@nestjs/swagger";"#.to_owned(),
        contract_document_import(
            "assertComponentsHeld, assertOpenApi31, type ComponentSections, mergeComponents",
            style,
        ),
        String::new(),
        format!("const API_ID = {};", string_literal(&ir.api.id)),
        String::new(),
        "interface ContractOperationDocs {".to_owned(),
        "  operation: ApiOperationOptions;".to_owned(),
        "  parameters: ApiParamOptions[];".to_owned(),
        "  body?: { media: string[]; options: Parameters<typeof ApiBody>[0] };".to_owned(),
        "  responses: Record<string, ApiResponseOptions>;".to_owned(),
        "}".to_owned(),
        String::new(),
        "// Each value is JSON text, parsed per call: a fresh object for every decorator, as `@nestjs/swagger` keeps what it is given.".to_owned(),
        "const OPERATION_DOCS: Readonly<Record<string, string>> = {".to_owned(),
    ];

    lines.extend(operations);
    lines.extend([
        "};".to_owned(),
        String::new(),
        format!("const CONTRACT_COMPONENTS: Readonly<Record<string, Readonly<Record<string, unknown>>>> = {components_json};"),
    ]);
    lines.extend(DOCS_MODULE_TAIL.map(str::to_owned));

    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonError;
    use serde_json::json;

    use super::*;

    fn body(value: &serde_json::Value) -> Result<JsonValue, JsonError> {
        JsonValue::try_from(value.clone())
    }

    #[test]
    fn a_body_keeps_its_members_beside_the_content_and_takes_the_first_media_schema()
    -> Result<(), JsonError> {
        let request_body = body(&json!({
            "required": true,
            "content": {
                "application/json": { "schema": { "$ref": "#/components/schemas/Task" } },
                "application/x-yaml": { "schema": { "$ref": "#/components/schemas/Task" } }
            },
            "description": "A task."
        }))?;
        let mut refusals = Vec::new();
        let docs = request_body_of(
            &OperationId::from_static("createTask"),
            Some(&request_body),
            &mut refusals,
        );

        assert_eq!(refusals, vec![]);
        assert_eq!(
            docs.map(|docs| (docs.media, stringify_json(&JsonValue::Object(docs.options)))),
            Some((
                vec!["application/json".to_owned(), "application/x-yaml".to_owned()],
                r##"{"required":true,"description":"A task.","schema":{"$ref":"#/components/schemas/Task"}}"##.to_owned()
            ))
        );

        Ok(())
    }

    #[test]
    fn media_types_with_different_schemas_are_refused_once_for_the_operation()
    -> Result<(), JsonError> {
        let request_body = body(&json!({
            "content": {
                "application/json": { "schema": { "type": "object" } },
                "text/plain": { "schema": { "type": "string" } }
            }
        }))?;
        let mut refusals = Vec::new();

        request_body_of(
            &OperationId::from_static("createTask"),
            Some(&request_body),
            &mut refusals,
        );

        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "nativeDocs.requestBody.media.unsupported");
        assert_eq!(
            refusals[0].operation.as_ref().map(OperationId::as_str),
            Some("createTask")
        );

        Ok(())
    }

    #[test]
    fn a_media_type_without_a_schema_differs_from_one_with_a_schema_and_two_without_agree()
    -> Result<(), JsonError> {
        let mixed = body(&json!({ "content": { "a/b": {}, "c/d": { "schema": null } } }))?;
        let alike = body(&json!({ "content": { "a/b": {}, "c/d": 3 } }))?;
        let mut mixed_refusals = Vec::new();
        let mut alike_refusals = Vec::new();

        request_body_of(
            &OperationId::from_static("op"),
            Some(&mixed),
            &mut mixed_refusals,
        );
        request_body_of(
            &OperationId::from_static("op"),
            Some(&alike),
            &mut alike_refusals,
        );

        assert_eq!(mixed_refusals.len(), 1);
        assert_eq!(alike_refusals, vec![]);

        Ok(())
    }

    #[test]
    fn a_body_that_is_no_object_has_no_docs_and_a_content_that_is_no_object_has_no_media()
    -> Result<(), JsonError> {
        let mut refusals = Vec::new();
        let id = OperationId::from_static("op");

        assert!(request_body_of(&id, Some(&body(&json!([1]))?), &mut refusals).is_none());
        assert!(request_body_of(&id, None, &mut refusals).is_none());

        let docs = request_body_of(
            &id,
            Some(&body(&json!({ "content": 4, "required": false }))?),
            &mut refusals,
        )
        .map(|docs| {
            (
                docs.media.len(),
                stringify_json(&JsonValue::Object(docs.options)),
            )
        });

        assert_eq!(docs, Some((0, r#"{"required":false}"#.to_owned())));

        Ok(())
    }
}
