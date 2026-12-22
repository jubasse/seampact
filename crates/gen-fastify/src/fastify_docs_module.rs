//! The `fastify-docs` module of one api: the operations and components of seampact's document, and
//! the `transformObject` for `@fastify/swagger` that replaces the entries it built for the api's
//! routes with them.

use seampact_diagnostics::InternalError;
use seampact_family_node_server::NativeDocsContract;
use seampact_family_node_server::contract_document_import;
use seampact_family_typescript::string_literal;
use seampact_ir::ContractIr;
use seampact_json::{JsonValue, stringify_json};
use seampact_target::ImportSpecifierStyle;
use seampact_target::{Refusal, TargetFailure};

/// The module name of the api's docs module, re-exported by the index.
pub const FASTIFY_DOCS_MODULE: &str = "fastify-docs";

/// The path as the Fastify route registers it: each `{name}` placeholder becomes `{p<position>}`,
/// counted from 1. A placeholder is the pattern `\{[^}]+\}`: a name, never empty, and no `}`
/// inside.
fn generated_route_path(template: &str) -> String {
    let mut path = String::new();
    let mut position = 0;
    let mut remaining = template;

    while let Some((before, after_open)) = remaining.split_once('{') {
        path.push_str(before);

        match after_open.split_once('}') {
            Some((name, rest)) if !name.is_empty() => {
                position += 1;
                path.push_str(&placeholder_name(position));
                remaining = rest;
            }
            _ => {
                path.push('{');
                remaining = after_open;
            }
        }
    }

    path.push_str(remaining);

    path
}

/// The generated name of the placeholder at `position`.
fn placeholder_name(position: usize) -> String {
    ["{p".to_owned(), position.to_string(), "}".to_owned()].concat()
}

/// The wildcard routes of the base paths, which the boundary registers to answer any method below
/// a base path.
fn base_path_wildcards(ir: &ContractIr) -> Vec<String> {
    let mut base_paths: Vec<&str> = Vec::new();

    for surface in ir.api.surfaces.values() {
        if !base_paths.contains(&surface.prefix.as_str()) {
            base_paths.push(&surface.prefix);
        }
    }

    base_paths
        .into_iter()
        .filter(|base_path| !base_path.is_empty())
        .map(|base_path| format!("{base_path}/{{*}}"))
        .collect()
}

/// The source of the `fastify-docs` module.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation the document does not describe.
pub fn fastify_docs_module_source(
    ir: &ContractIr,
    contract: &NativeDocsContract<'_>,
    style: ImportSpecifierStyle,
    _refusals: &mut Vec<Refusal>,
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
        let operation_text = stringify_json(&JsonValue::Object(documented.operation.clone()));

        operations.push(format!(
            "{{ method: {}, path: {}, generatedPath: {}, operation: {} }},",
            string_literal(documented.method),
            string_literal(documented.path),
            string_literal(&generated_route_path(documented.path)),
            string_literal(&operation_text)
        ));
    }

    let wildcards = base_path_wildcards(ir)
        .iter()
        .map(|wildcard| JsonValue::text(wildcard))
        .collect();
    let components_json =
        stringify_json(&JsonValue::Object(contract.components.clone().into_owned()));
    let mut lines = vec![
        r#"import type { SwaggerTransformObject } from "@fastify/swagger";"#.to_owned(),
        contract_document_import(
            "assertOpenApi31, type ComponentSections, mergeComponents",
            style,
        ),
        String::new(),
        format!("const API_ID = {};", string_literal(ir.api.id.as_str())),
        String::new(),
        "// Each operation is JSON text, parsed per call: a fresh object for every document the app writes.".to_owned(),
        "const CONTRACT_OPERATIONS: readonly { method: string; path: string; generatedPath: string; operation: string }[] = [".to_owned(),
    ];

    lines.extend(operations);
    lines.extend([
        "];".to_owned(),
        String::new(),
        "// The paths of the routes that answer any method below a base path, which the boundary registers.".to_owned(),
        format!("const BASE_PATH_WILDCARDS: readonly string[] = {};", stringify_json(&JsonValue::Array(wildcards))),
        String::new(),
        format!("const CONTRACT_COMPONENTS: Readonly<Record<string, Readonly<Record<string, unknown>>>> = {components_json};"),
        String::new(),
        "/**".to_owned(),
        " * The `transformObject` option of `@fastify/swagger` (dynamic mode, `openapi: { openapi: '3.1.0' }`): replaces the".to_owned(),
        " * entries it built for the api's routes with seampact's operation objects and adds the api's components. Register".to_owned(),
        " * it once per api (compose them with `inner`); `inner` is the app's own `transformObject`, which then runs on the".to_owned(),
        " * result. A component the document already holds with another value throws.".to_owned(),
        " */".to_owned(),
        "export function contractSwaggerTransformObject(inner?: SwaggerTransformObject): SwaggerTransformObject {".to_owned(),
        "  return (documentObject) => {".to_owned(),
        r#"    if (!("openapiObject" in documentObject)) {"#.to_owned(),
        format!("      throw new Error(\"seampact: the Fastify docs of api '{}' need @fastify/swagger in OpenAPI mode; set openapi: {{ openapi: '3.1.0' }} in its options.\");", ir.api.id),
        "    }".to_owned(),
        String::new(),
        "    const { openapiObject } = documentObject;".to_owned(),
        String::new(),
        "    assertOpenApi31(openapiObject.openapi, API_ID);".to_owned(),
        String::new(),
        "    const paths: Record<string, Record<string, unknown> | undefined> = Object.fromEntries(Object.entries(openapiObject.paths ?? {}));".to_owned(),
        String::new(),
        "    for (const { method, generatedPath } of CONTRACT_OPERATIONS) {".to_owned(),
        "      const kept = { ...paths[generatedPath] };".to_owned(),
        String::new(),
        "      delete kept[method];".to_owned(),
        String::new(),
        "      if (Object.keys(kept).length === 0) delete paths[generatedPath];".to_owned(),
        "      else paths[generatedPath] = kept;".to_owned(),
        "    }".to_owned(),
        String::new(),
        "    for (const wildcard of BASE_PATH_WILDCARDS) delete paths[wildcard];".to_owned(),
        String::new(),
        "    for (const { method, path, operation } of CONTRACT_OPERATIONS) {".to_owned(),
        "      paths[path] = { ...paths[path], [method]: JSON.parse(operation) };".to_owned(),
        "    }".to_owned(),
        String::new(),
        "    const held: ComponentSections = Object.fromEntries(Object.entries(openapiObject.components ?? {}));".to_owned(),
        "    const completed = { ...openapiObject, paths, components: mergeComponents(held, CONTRACT_COMPONENTS, API_ID) };".to_owned(),
        String::new(),
        "    return inner === undefined ? completed : inner({ openapiObject: completed });".to_owned(),
        "  };".to_owned(),
        "}".to_owned(),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_placeholder_is_named_by_its_position() {
        assert_eq!(
            generated_route_path("/v1/{channelId}/tasks/{taskId}"),
            "/v1/{p1}/tasks/{p2}"
        );
        assert_eq!(generated_route_path("/plain"), "/plain");
    }

    #[test]
    fn a_placeholder_needs_a_name_and_runs_to_the_first_closing_brace() {
        assert_eq!(generated_route_path("/a/{}/b"), "/a/{}/b");
        assert_eq!(generated_route_path("/{}{id}"), "/{}{p1}");
        assert_eq!(generated_route_path("/{{id}"), "/{p1}");
        assert_eq!(generated_route_path("/{id"), "/{id");
        assert_eq!(generated_route_path("/{id}:{é}"), "/{p1}:{p2}");
    }
}
