//! The api's contract class the runtime reads (`ContractClass.php`): the IR view of the kept
//! operations and the declarations they read, the PHP class of each schema, enum, operation
//! part, result and identity, and the framework routes the boot check lets through, all as
//! constant arrays `OPcache` keeps between requests.

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, IdentityId, Operation, OperationId, Param, Schema};
use seampact_json::{JsonNumber, JsonValue};
use seampact_plan::mark_guest_field_rights;
use seampact_plan::server_forms::{KeptForms, ResponseHeaderValue, StatusHeaders, handler_headers};
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteScope, GENERATOR_VERSION, TargetFailure,
};

use crate::api_declarations::declaration_parts::{class_declaration, public_constant};
use crate::api_declarations::identity_declarations::principal_properties;
use crate::api_layout::ApiLayout;
use crate::class_file::PhpClassFile;
use crate::contract_facts::schemes_of;
use crate::identifier_names::member_identifier_of;
use crate::language_rules::LanguageRules;
use crate::languages::php_float_text;
use crate::tree::{ArrayEntry, ArrayLayout, Declaration, Expression, Member, Modifier};

/// The IR members the runtime reads; the others stay out of the constant.
const IR_MEMBERS: [&str; 12] = [
    "api",
    "errors",
    "formats",
    "identities",
    "schemes",
    "scopes",
    "rights",
    "rules",
    "buckets",
    "pagings",
    "schemas",
    "enums",
];

const OPERATIONS_MEMBER: &str = "operations";

/// The names a target gives the classes the boundary runtime reads (`BoundaryNames.php`): the
/// contract class, the class holding the route table, the target's own entries in an
/// operation's types, the api's unexpected-error listener interface and its input rules
/// interface. The identities' classes are the layout's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryNames {
    /// The contract class.
    pub contract_class: String,
    /// The class whose `DEFAULTS` and `ROUTES` constants the runtime's `ApiContract` reads.
    pub routes_class: String,
    /// The api's own `UnexpectedErrorListener` interface, the container key the runtime looks
    /// the app's listener up by.
    pub unexpected_error_listener: String,
    /// The api's own input rules interface, the contract types entry the runtime checks rule
    /// sets against; `None` for a target that runs no input rules yet.
    pub input_rules: Option<String>,
    /// The target's own classes of each kept operation, appended to its types.
    pub operation_classes: IndexMap<OperationId, Vec<(String, String)>>,
}

/// What the contract class is built from.
#[derive(Debug, Clone, Copy)]
pub struct ContractClassInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The forms the entry keeps.
    pub kept: &'run KeptForms,
    /// The names of the api's classes, with the identities the target claimed.
    pub layout: &'run ApiLayout,
    /// The target's names.
    pub names: &'run BoundaryNames,
    /// The app routes the entry's `frameworkRoutes` lets through the boot check.
    pub framework_routes: &'run [FrameworkRouteAllowance],
    /// Which app routes the boot check reads.
    pub framework_route_scope: FrameworkRouteScope,
    /// The entry's `mount`, the prefix of every contract path; empty for none.
    pub mount: &'run str,
}

/// The contract class declaration and the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the IR does not encode, or holds a name no member
/// identifier exists for.
pub fn contract_class_declaration(
    input: &ContractClassInput<'_>,
) -> Result<(PhpClassFile, Declaration), TargetFailure> {
    let file = PhpClassFile::new(input.layout.rules(), &input.names.contract_class);
    let api = input.ir.api.id.as_str();
    let mut declaration = class_declaration(
        file.short_name(),
        vec![format!(
            "The contract of api '{api}' as its boundary reads it."
        )],
        vec![Modifier::Final],
    );

    declaration.members = vec![
        constant("API", &[], text(api)),
        constant(
            "GENERATED_BY",
            &[
                "The seampact version that generated this code; the boot refuses a runtime of another minor or a lower patch.",
            ],
            text(GENERATOR_VERSION),
        ),
        constant("ROUTES_CLASS", &[], text(&input.names.routes_class)),
        constant(
            "IR",
            &["The IR of the kept operations and the declarations the boundary reads."],
            ir_view(input)?,
        ),
        constant(
            "TYPES",
            &["The PHP class of each schema, enum, operation part, result and identity."],
            types(input)?,
        ),
        constant(
            "FRAMEWORK_ROUTES",
            &["The app routes the entry's `frameworkRoutes` lets through the boot check."],
            framework_routes(input.framework_routes),
        ),
        constant(
            "FRAMEWORK_ROUTE_SCOPE",
            &[
                "The app routes the boot check reads: `contract` those under the api's base paths, `strict` every one.",
            ],
            text(scope_text(input.framework_route_scope)),
        ),
        constant(
            "MOUNT",
            &["The entry's `mount`, the path prefix every contract route is served under."],
            text(input.mount),
        ),
    ];

    Ok((file, declaration))
}

fn constant(name: &str, doc: &[&str], value: Expression) -> Member {
    let doc_lines: Vec<String> = doc.iter().map(|line| (*line).to_owned()).collect();

    Member::Constant(public_constant(name, doc_lines, value))
}

fn scope_text(scope: FrameworkRouteScope) -> &'static str {
    match scope {
        FrameworkRouteScope::Contract => "contract",
        FrameworkRouteScope::Strict => "strict",
    }
}

fn framework_routes(routes: &[FrameworkRouteAllowance]) -> Expression {
    list(
        routes
            .iter()
            .map(|route| {
                map(vec![
                    (
                        "method",
                        route.method.as_deref().map_or(Expression::Null, text),
                    ),
                    ("path", text(&route.path)),
                ])
            })
            .collect(),
    )
}

// The IR members the runtime reads, and the kept operations that have names.
fn ir_view(input: &ContractClassInput<'_>) -> Result<Expression, TargetFailure> {
    let json = input
        .ir
        .to_json_value()
        .map_err(|error| InternalError::new(format!("the IR did not encode as JSON: {error}")))?;
    let JsonValue::Object(document) = &json else {
        return Err(InternalError::new("The IR did not encode as a JSON object.").into());
    };
    let mut entries = Vec::new();

    for member in IR_MEMBERS {
        let value = document
            .get(member)
            .map_or_else(empty_array, json_expression);

        entries.push(ArrayEntry::keyed(text(member), value));
    }

    let operations = document.array_member(OPERATIONS_MEMBER);
    let kept_operations: Vec<Expression> = input
        .kept
        .operations
        .iter()
        .filter(|kept| input.layout.operation(kept.operation_id.as_str()).is_some())
        .filter_map(|kept| {
            let mut view = operations.get(kept.index)?.clone();

            mark_guest_field_rights(input.ir, input.ir.operations.get(kept.index)?, &mut view);

            Some(json_expression(&view))
        })
        .collect();

    entries.push(ArrayEntry::keyed(
        text(OPERATIONS_MEMBER),
        list(kept_operations),
    ));

    Ok(array(entries))
}

fn types(input: &ContractClassInput<'_>) -> Result<Expression, TargetFailure> {
    let mut entries = vec![
        ArrayEntry::keyed(text("schemas"), schema_types(input)?),
        ArrayEntry::keyed(text("enums"), enum_types(input)),
        ArrayEntry::keyed(text("operations"), operation_types(input)?),
        ArrayEntry::keyed(text("identities"), identity_types(input)?),
        ArrayEntry::keyed(
            text("unexpectedErrorListener"),
            text(&input.names.unexpected_error_listener),
        ),
    ];

    if let Some(input_rules) = &input.names.input_rules {
        entries.push(ArrayEntry::keyed(text("inputRules"), text(input_rules)));
    }

    Ok(array(entries))
}

fn schema_types(input: &ContractClassInput<'_>) -> Result<Expression, TargetFailure> {
    let mut schemas = Vec::new();

    for schema_id in &input.kept.objects {
        let Some(Schema::Object(schema)) = input.ir.schemas.get(schema_id.as_str()) else {
            continue;
        };
        let mut members = Vec::new();

        for property in &schema.properties {
            let member = member_identifier_of(
                input.layout.rules(),
                &property.name,
                property.code_name.as_ref(),
            )?;

            members.push(ArrayEntry::keyed(
                php_array_key(&property.name),
                optional_text(member.as_deref()),
            ));
        }

        let class = input.layout.schema_class(schema_id.as_str());
        let entry = map(vec![
            ("class", optional_text(class)),
            ("members", array(members)),
        ]);

        schemas.push(ArrayEntry::keyed(php_array_key(schema_id.as_str()), entry));
    }

    Ok(array(schemas))
}

fn enum_types(input: &ContractClassInput<'_>) -> Expression {
    array(
        input
            .kept
            .enums
            .iter()
            .map(|enum_id| {
                let class = input.layout.enum_class(enum_id.as_str());

                ArrayEntry::keyed(php_array_key(enum_id.as_str()), optional_text(class))
            })
            .collect(),
    )
}

fn operation_types(input: &ContractClassInput<'_>) -> Result<Expression, TargetFailure> {
    let mut types = Vec::new();

    for kept in &input.kept.operations {
        let (Some(names), Some(operation)) = (
            input.layout.operation(kept.operation_id.as_str()),
            input.ir.operations.get(kept.index),
        ) else {
            continue;
        };
        let headers = handler_headers(operation);
        let mut parts = Vec::new();

        for (part, class, params) in [
            ("path", &names.path, operation.params.path.iter().collect()),
            (
                "query",
                &names.query,
                operation.params.query.iter().collect(),
            ),
            ("headers", &names.headers, headers),
        ] {
            if !params.is_empty() {
                parts.push(ArrayEntry::keyed(
                    text(part),
                    map(vec![
                        ("class", text(class)),
                        ("members", param_members(input.layout.rules(), &params)?),
                    ]),
                ));
            }
        }

        let responses = names
            .responses
            .iter()
            .map(|(status, class)| ArrayEntry::keyed(Expression::Integer(*status), text(class)))
            .collect();
        let mut entry = vec![
            ArrayEntry::keyed(text("input"), text(&names.input)),
            ArrayEntry::keyed(text("parts"), array(parts)),
            ArrayEntry::keyed(text("responses"), array(responses)),
            ArrayEntry::keyed(text("errors"), text(&names.errors)),
        ];

        for (key, class) in input
            .names
            .operation_classes
            .get(&kept.operation_id)
            .into_iter()
            .flatten()
        {
            entry.push(ArrayEntry::keyed(text(key), text(class)));
        }

        if let Some(response_headers) = input.kept.response_headers.get(&kept.operation_id)
            && !response_headers.is_empty()
        {
            entry.push(ArrayEntry::keyed(
                text("responseHeaders"),
                response_header_types(response_headers),
            ));
        }

        types.push(ArrayEntry::keyed(
            php_array_key(operation_id_text(operation)),
            array(entry),
        ));
    }

    Ok(array(types))
}

fn operation_id_text(operation: &Operation) -> &str {
    operation.id.as_str()
}

fn param_members(rules: &LanguageRules, params: &[&Param]) -> Result<Expression, TargetFailure> {
    let mut members = Vec::new();

    for param in params {
        let member = member_identifier_of(rules, &param.name, None)?;

        members.push(ArrayEntry::keyed(
            php_array_key(&param.name),
            optional_text(member.as_deref()),
        ));
    }

    Ok(array(members))
}

fn response_header_types(headers: &[StatusHeaders]) -> Expression {
    array(
        headers
            .iter()
            .map(|status_headers| {
                let entries = status_headers
                    .entries
                    .iter()
                    .map(|header| {
                        let name = ("name", text(&header.name));

                        match &header.value {
                            ResponseHeaderValue::Text(value) => {
                                map(vec![("kind", text("text")), name, ("value", text(value))])
                            }
                            ResponseHeaderValue::SuccessorLink { path, rel } => map(vec![
                                ("kind", text("successorLink")),
                                name,
                                ("path", text(path)),
                                ("rel", text(rel)),
                            ]),
                            ResponseHeaderValue::EntityTag { field } => map(vec![
                                ("kind", text("entityTag")),
                                name,
                                ("field", text(field)),
                            ]),
                        }
                    })
                    .collect();

                ArrayEntry::keyed(
                    Expression::Integer(i64::from(status_headers.status)),
                    list(entries),
                )
            })
            .collect(),
    )
}

fn identity_types(input: &ContractClassInput<'_>) -> Result<Expression, TargetFailure> {
    let mut identities = Vec::new();

    for (identity, classes) in input.layout.identities() {
        let mut schemes = Vec::new();

        for scheme in schemes_of(input.ir, input.kept, identity) {
            let member = member_identifier_of(input.layout.rules(), scheme.as_str(), None)?;

            schemes.push(ArrayEntry::keyed(
                php_array_key(scheme.as_str()),
                optional_text(member.as_deref()),
            ));
        }

        let accessors = principal_accessors(input.layout.rules(), input.ir, identity)?;

        let entry = map(vec![
            ("hook", text(&classes.hook)),
            ("credentials", text(&classes.credentials)),
            ("principal", text(&classes.principal)),
            ("principalMembers", text(&classes.principal_members)),
            ("schemes", array(schemes)),
            ("principalAccessors", accessors),
        ]);

        identities.push(ArrayEntry::keyed(php_array_key(identity.as_str()), entry));
    }

    Ok(array(identities))
}

// The accessor of each member of the identity's principal, by the member's wire name.
fn principal_accessors(
    rules: &LanguageRules,
    ir: &ContractIr,
    identity: &IdentityId,
) -> Result<Expression, TargetFailure> {
    let mut accessors = Vec::new();

    for (property, _) in principal_properties(ir, identity) {
        if let Some(accessor) =
            member_identifier_of(rules, &property.name, property.code_name.as_ref())?
        {
            accessors.push(ArrayEntry::keyed(
                php_array_key(&property.name),
                text(&accessor),
            ));
        }
    }

    Ok(array(accessors))
}

/// A JSON value as PHP's `json_decode` into arrays reads it: an object and a list are arrays,
/// and a key that is a canonical decimal integer is an integer key.
fn json_expression(value: &JsonValue) -> Expression {
    match value {
        JsonValue::Null => Expression::Null,
        JsonValue::Bool(flag) => Expression::Boolean(*flag),
        JsonValue::Number(number) => number_expression(number),
        JsonValue::String(text_value) => text(text_value),
        JsonValue::Array(items) => list(items.iter().map(json_expression).collect()),
        JsonValue::Object(object) => array(
            object
                .iter()
                .map(|(key, member)| ArrayEntry::keyed(php_array_key(key), json_expression(member)))
                .collect(),
        ),
    }
}

// An integer PHP reads as an `int`, any other number as a `float`.
fn number_expression(number: &JsonNumber) -> Expression {
    let exact = number
        .exact_digits()
        .and_then(|digits| digits.parse::<i64>().ok());

    if let Some(integer) = exact {
        return Expression::Integer(integer);
    }

    let value = number.to_f64();

    if number.is_integer() && value.abs() < INTEGER_LIMIT {
        // An integer valued `f64` below 2^63 prints exactly, with no fraction.
        if let Ok(integer) = format!("{value:.0}").parse::<i64>() {
            return Expression::Integer(integer);
        }
    }

    Expression::Number(php_float_text(value))
}

/// 2^63, as an `f64`: an integer valued number below it in magnitude is an `i64`.
const INTEGER_LIMIT: f64 = 9_223_372_036_854_775_808.0;

/// The key PHP gives `key` in an array: an integer when it is a canonical decimal integer.
pub(crate) fn php_array_key(key: &str) -> Expression {
    let is_canonical = key == "0"
        || key
            .strip_prefix('-')
            .unwrap_or(key)
            .strip_prefix(|first: char| ('1'..='9').contains(&first))
            .is_some_and(|rest| rest.chars().all(|digit| digit.is_ascii_digit()));

    match key.parse::<i64>() {
        Ok(number) if is_canonical => Expression::Integer(number),
        _ => text(key),
    }
}

fn text(value: &str) -> Expression {
    Expression::StringLiteral(value.to_owned())
}

fn optional_text(value: Option<&str>) -> Expression {
    value.map_or(Expression::Null, text)
}

fn array(entries: Vec<ArrayEntry>) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries,
    }
}

fn list(values: Vec<Expression>) -> Expression {
    array(values.into_iter().map(ArrayEntry::listed).collect())
}

fn map(entries: Vec<(&str, Expression)>) -> Expression {
    array(
        entries
            .into_iter()
            .map(|(key, value)| ArrayEntry::keyed(text(key), value))
            .collect(),
    )
}

fn empty_array() -> Expression {
    array(Vec::new())
}
