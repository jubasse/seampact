//! The api's contract table: the IR view of the kept operations, the declarations they read and the
//! entry's settings, as JSON text the runtime reads with its own mapper.
//!
//! It is the IR itself with the members only tooling reads removed, so no third format exists
//! between the IR and the boundary. The facts read from removed members are in the settings: which
//! header params count for an idempotency fingerprint and the response headers the boundary writes
//! from a response's own IR headers.

use std::collections::HashSet;

use seampact_code_model::{
    Argument, DeclarationKind, Expression, JAVA, Member, Modifier, Statement, TypeUse, Visibility,
    doc_lines, java_classes, short_name_of, static_member,
};
use seampact_diagnostics::InternalError;
use seampact_json::{JsonObject, JsonValue, stringify_json};
use seampact_plan::mark_guest_field_rights;
use seampact_target::TargetFailure;

use crate::java_declarations::{java_method, public_declaration};
use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::spring_layout::SpringLayout;

// IR members only tooling reads; the boundary never does.
const TOOLING_MEMBERS: [&str; 5] = ["derivedFrom", "origin", "docs", "examples", "maturity"];
// The declarations the boundary reads beside the kept operations and the schemas and enums they
// reach.
const DECLARATION_MEMBERS: [&str; 10] = [
    "api",
    "errors",
    "formats",
    "pagings",
    "identities",
    "schemes",
    "scopes",
    "rights",
    "rules",
    "buckets",
];
// A Java string constant holds at most 65535 UTF-8 bytes: a chunk of 8000 characters always fits.
const CHUNK_CHARACTERS: usize = 8000;
const EXEMPT_IDEMPOTENCY: &str = "exempt";
// The one derived header param that is part of the request: it selects the body variant of a
// header-tagged union.
const UNION_TAG_DERIVATION: &str = "union.headerTag";
const FRAMEWORK_DOCS_KEEP: &str = "keep";
const HOOKS_OFF: &str = "off";
// Which app routes the framework-route check reads: those under the contract's base paths, or
// every one.
const STRICT_SCOPE: &str = "strict";
const CONTRACT_SCOPE: &str = "contract";

/// The settings of a spring-boot entry the boundary reads, already validated.
#[derive(Debug, Clone, PartialEq)]
pub struct ContractTableSettings {
    /// What the boundary does with a response the contract does not declare, as written.
    pub responses: String,
    /// Whether the boundary validates request bodies.
    pub body_validation: bool,
    /// What the boundary does with the framework's own `ETag`, as written.
    pub framework_etag: String,
    /// Whether the boundary answers the routes no operation matches.
    pub catch_all: bool,
    /// What happens to the framework's own docs routes, as written (`keep` or `off`); `None`
    /// reads as `keep`.
    pub framework_docs: Option<String>,
    /// The framework routes the boot check knows, each as its JSON object.
    pub framework_routes: Vec<JsonValue>,
    /// The mount path of the api.
    pub mount: String,
    /// The entry's `bootCheck` artefact, `None` when it sets none.
    pub boot_check: Option<JsonValue>,
    /// The response headers the boundary writes, as the JSON object per operation.
    pub response_headers: JsonValue,
}

/// The contract table class of the api.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the IR does not encode as JSON.
pub fn contract_table_type(
    layout: &SpringLayout<'_>,
    settings: &ContractTableSettings,
) -> Result<GeneratedType, TargetFailure> {
    let class_name = &layout.api_classes().contract_table;
    let text = stringify_json(&contract_table(layout, settings)?);
    let characters: Vec<char> = text.chars().collect();
    let chunks: Vec<String> = characters
        .chunks(CHUNK_CHARACTERS)
        .map(|chunk| chunk.iter().collect())
        .collect();
    let simple_name = short_name_of(&JAVA, class_name);
    let names = JavaFileNames::new(layout, class_name);
    let mut table = public_declaration(DeclarationKind::Class, simple_name);
    let mut arguments = vec![Argument::positional(Expression::StringLiteral(
        String::new(),
    ))];

    arguments.extend(
        chunks
            .into_iter()
            .map(|chunk| Argument::positional(Expression::StringLiteral(chunk))),
    );

    let join = Expression::ContinuedCall {
        callee: Box::new(static_member(java_classes::STRING, "join")),
        arguments,
    };

    table.doc = doc_lines(&format!(
        "The contract of the api '{}' as its boundary reads it: the IR view of the kept operations and the entry's settings.",
        layout.ir().api.id
    ));
    table.modifiers = vec![Modifier::Final];
    table.members = vec![
        Member::Method(java_method(
            simple_name,
            Visibility::Private,
            Vec::new(),
            None,
            Some(Vec::new()),
        )),
        Member::Method(java_method(
            "json",
            Visibility::Public,
            vec![Modifier::Static],
            Some(TypeUse::named(java_classes::STRING)),
            Some(vec![Statement::Return(Some(join))]),
        )),
    ];

    Ok(names.finish(table))
}

fn contract_table(
    layout: &SpringLayout<'_>,
    settings: &ContractTableSettings,
) -> Result<JsonValue, TargetFailure> {
    let encoded = layout
        .ir()
        .to_json_value()
        .map_err(|error| InternalError::new(error.to_string()))?;
    let JsonValue::Object(ir) = encoded else {
        return Err(InternalError::new("The IR does not encode as a JSON object.").into());
    };
    let kept_operations: HashSet<&str> = layout
        .kept()
        .operations
        .iter()
        .map(|kept| kept.operation_id.as_str())
        .collect();
    let operations: Vec<JsonValue> = ir
        .array_member("operations")
        .iter()
        .zip(&layout.ir().operations)
        .filter(|(_, operation)| kept_operations.contains(operation.id.as_str()))
        .map(|(view, operation)| {
            let mut view = view.clone();

            mark_guest_field_rights(layout.ir(), operation, &mut view);

            view
        })
        .collect();
    let kept_schemas: HashSet<&str> = layout
        .kept()
        .objects
        .iter()
        .map(seampact_ir::SchemaId::as_str)
        .collect();
    let kept_enums: HashSet<&str> = layout
        .kept()
        .enums
        .iter()
        .map(seampact_ir::EnumId::as_str)
        .collect();
    let mut view = JsonObject::new();

    for member in DECLARATION_MEMBERS {
        if let Some(value) = ir.get(member) {
            view.insert(member.to_owned(), value.clone());
        }
    }

    let settings_json = settings_object(settings, &operations);

    view.insert("operations".to_owned(), JsonValue::Array(operations));
    view.insert(
        "schemas".to_owned(),
        only_keys(&ir, "schemas", &kept_schemas),
    );
    view.insert("enums".to_owned(), only_keys(&ir, "enums", &kept_enums));
    view.insert("settings".to_owned(), settings_json);

    Ok(without_tooling_members(JsonValue::Object(view)))
}

// The members of the object `key` of `ir` whose name is in `kept`.
fn only_keys(ir: &JsonObject, key: &str, kept: &HashSet<&str>) -> JsonValue {
    let mut filtered = JsonObject::new();

    if let Some(object) = ir.object_member(key) {
        for (name, value) in object
            .iter()
            .filter(|(name, _)| kept.contains(name.as_str()))
        {
            filtered.insert(name.clone(), value.clone());
        }
    }

    JsonValue::Object(filtered)
}

fn settings_object(settings: &ContractTableSettings, operations: &[JsonValue]) -> JsonValue {
    let boot_check = settings.boot_check.as_ref();
    let every_check = boot_check != Some(&JsonValue::Bool(false));
    let checks = match boot_check {
        Some(JsonValue::Object(checks)) => Some(checks),
        _ => None,
    };
    let framework_routes_check = checks.and_then(|checks| checks.get("frameworkRoutes"));
    let hooks_off = checks
        .and_then(|checks| checks.get("hooks"))
        .is_some_and(|hooks| *hooks == JsonValue::text(HOOKS_OFF));
    let strict_scope = framework_routes_check == Some(&JsonValue::text(STRICT_SCOPE));
    let boot_check_json = JsonValue::object([
        ("hooks", JsonValue::Bool(every_check && !hooks_off)),
        ("handlers", JsonValue::Bool(every_check)),
        (
            "frameworkRoutes",
            JsonValue::Bool(every_check && framework_routes_check != Some(&JsonValue::Bool(false))),
        ),
        (
            "frameworkRouteScope",
            JsonValue::text(if strict_scope {
                STRICT_SCOPE
            } else {
                CONTRACT_SCOPE
            }),
        ),
    ]);

    JsonValue::object([
        ("responses", JsonValue::text(&settings.responses)),
        ("bodyValidation", JsonValue::Bool(settings.body_validation)),
        ("frameworkEtag", JsonValue::text(&settings.framework_etag)),
        ("catchAll", JsonValue::Bool(settings.catch_all)),
        (
            "frameworkDocs",
            JsonValue::text(
                settings
                    .framework_docs
                    .as_deref()
                    .unwrap_or(FRAMEWORK_DOCS_KEEP),
            ),
        ),
        (
            "frameworkRoutes",
            JsonValue::Array(settings.framework_routes.clone()),
        ),
        ("mount", JsonValue::text(&settings.mount)),
        ("bootCheck", boot_check_json),
        ("fingerprintHeaders", fingerprint_headers(operations)),
        ("responseHeaders", settings.response_headers.clone()),
    ])
}

/// Per idempotent operation, the header params the author declared and a union tag, lower case:
/// the only headers its fingerprint digests. Any other header param the compiler derives (trace,
/// deadline, the key, CSRF) changes on a retry.
#[must_use]
pub fn fingerprint_headers(operations: &[JsonValue]) -> JsonValue {
    let mut fingerprints = JsonObject::new();

    for operation in operations {
        let JsonValue::Object(operation) = operation else {
            continue;
        };
        let Some(idempotency) = operation.object_member("idempotency") else {
            continue;
        };

        if idempotency.text_member("kind") == Some(EXEMPT_IDEMPOTENCY) {
            continue;
        }

        let Some(id) = operation.text_member("id") else {
            continue;
        };
        let header_params = operation
            .object_member("params")
            .map_or(&[][..], |params| params.array_member("header"));
        let counted: Vec<JsonValue> = header_params
            .iter()
            .filter_map(|param| match param {
                JsonValue::Object(object) if is_fingerprinted(object) => object.text_member("name"),
                _ => None,
            })
            .map(|name| JsonValue::text(&name.to_lowercase()))
            .collect();

        fingerprints.insert(id.to_owned(), JsonValue::Array(counted));
    }

    JsonValue::Object(fingerprints)
}

fn is_fingerprinted(header_param: &JsonObject) -> bool {
    let Some(derived_from) = header_param.object_member("derivedFrom") else {
        return true;
    };

    derived_from.text_member("derivation") == Some(UNION_TAG_DERIVATION)
}

fn without_tooling_members(value: JsonValue) -> JsonValue {
    match value {
        JsonValue::Object(object) => {
            let mut kept = JsonObject::new();

            for (name, member) in object {
                if !TOOLING_MEMBERS.contains(&name.as_str()) {
                    kept.insert(name, without_tooling_members(member));
                }
            }

            JsonValue::Object(kept)
        }
        JsonValue::Array(items) => {
            JsonValue::Array(items.into_iter().map(without_tooling_members).collect())
        }
        other => other,
    }
}
