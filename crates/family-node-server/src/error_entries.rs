//! The route table entries of the errors an operation declares, and of the api's error format.

use indexmap::IndexSet;
use seampact_ir::{ContractIr, MemberName, OperationError, SchemaId, Template, WireFormat};
use seampact_plan::JSON_MEDIA_TYPE;
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_inconsistent_ir, refuse_not_generated_yet,
};

use crate::param_members::{ParamMember, names_of, object_param_members, params_require_a_member};
use crate::plan_entry_values::template_value;
use crate::refusal_code;
use crate::route_table_source::{SourceValue, is_slot};
use crate::template_writes_slot::template_writes_slot;

const CODE_SLOT: &str = "code";
const PARAMS_SLOT: &str = "params";
const CODE_MEMBER: &str = "code";

/// The entry of an error an operation declares; a code the IR does not declare is pushed on
/// `refusals`, and the entry is `null`.
pub fn error_entry(
    ir: &ContractIr,
    error: &OperationError,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let code = error.code.as_str();
    let Some(declaration) = ir.errors.get(code) else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::ERROR_UNRESOLVED,
            &format!("The error code '{code}' is not declared"),
            location,
        ));

        return SourceValue::Null;
    };

    let params_schema = declaration.params.as_ref().map(SchemaId::as_str);
    let param_members = object_param_members(ir, params_schema);
    let roles: Vec<SourceValue> = match &error.roles {
        Some(bindings) => bindings
            .iter()
            .map(|binding| SourceValue::text(binding.role.as_str()))
            .collect(),
        None => declaration
            .default
            .iter()
            .map(|role| SourceValue::text(role.as_str()))
            .collect(),
    };
    let role_params = role_params_value(error, location, refusals);
    let required_members: Option<Vec<ParamMember>> = param_members.as_ref().map(|members| {
        members
            .iter()
            .filter(|member| member.required)
            .cloned()
            .collect()
    });
    let requires_params = params_require_a_member(params_schema, param_members.as_deref());

    SourceValue::object([
        ("code", SourceValue::text(code)),
        (
            "title",
            SourceValue::optional_text(declaration.title.as_deref()),
        ),
        ("status", SourceValue::integer(declaration.http.status)),
        ("nature", SourceValue::text(declaration.nature.as_str())),
        ("roles", SourceValue::List(roles)),
        ("roleParams", role_params),
        ("retryHeader", retry_header_value(error)),
        (
            "requiresParams",
            if requires_params {
                SourceValue::Boolean(true)
            } else {
                SourceValue::Undefined
            },
        ),
        (
            "requiredParams",
            names_value(names_of(required_members.as_deref())),
        ),
        (
            "paramNames",
            names_value(names_of(param_members.as_deref())),
        ),
        (
            "noStore",
            if declaration.no_store == Some(true) {
                SourceValue::Boolean(true)
            } else {
                SourceValue::Undefined
            },
        ),
    ])
}

// The params template of each role binding that has one, by role; absent when none has.
fn role_params_value(
    error: &OperationError,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let mut by_role: Vec<(&str, SourceValue)> = Vec::new();

    for (index, binding) in error.roles.iter().flatten().enumerate() {
        let Some(params) = &binding.params else {
            continue;
        };
        let params_location = location.below_index("roles", index).below(&["params"]);

        by_role.push((
            binding.role.as_str(),
            template_value(params, &params_location, refusals),
        ));
    }

    if by_role.is_empty() {
        return SourceValue::Undefined;
    }

    SourceValue::object(by_role)
}

fn retry_header_value(error: &OperationError) -> SourceValue {
    let Some(retry_header) = &error.retry_header else {
        return SourceValue::Undefined;
    };

    SourceValue::object([
        ("name", SourceValue::text(&retry_header.name)),
        ("param", SourceValue::text(&retry_header.param)),
        ("unit", SourceValue::text(retry_header.unit.as_str())),
    ])
}

fn names_value(names: Option<Vec<String>>) -> SourceValue {
    names.map_or(SourceValue::Undefined, |names| {
        SourceValue::List(names.iter().map(SourceValue::text).collect())
    })
}

/// The error format of the api: the media, the body template, the member that carries the code
/// and whether the params are merged into the body.
///
/// Several formats, error headers and a body that writes no code are pushed on `refusals`.
pub fn error_format(ir: &ContractIr, refusals: &mut Vec<Refusal>) -> SourceValue {
    let format_ids: IndexSet<&str> = ir
        .operations
        .iter()
        .map(|operation| operation.format.as_str())
        .collect();
    let format_id = format_ids.first().copied();
    let location = IrLocation::root().below(&["formats", format_id.unwrap_or("")]);

    if format_ids.len() > 1 {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatSeveral,
            "Several error formats in one api",
            &location,
        ));
    }

    let Some(format) = format_id.and_then(|id| ir.formats.get(id)) else {
        return default_error_format();
    };

    error_format_of(format, &location, refusals)
}

fn default_error_format() -> SourceValue {
    SourceValue::object([
        ("media", SourceValue::text(JSON_MEDIA_TYPE)),
        (
            "body",
            SourceValue::object([
                ("kind", SourceValue::text("object")),
                ("members", SourceValue::List(Vec::new())),
            ]),
        ),
        ("codeMember", SourceValue::text(CODE_MEMBER)),
        ("mergeParams", SourceValue::Boolean(false)),
    ])
}

fn error_format_of(
    format: &WireFormat,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let error_location = location.below(&["error"]);
    let body_location = error_location.below(&["body"]);

    if !format.error.headers.is_empty() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatErrorHeaders,
            "Error format headers",
            &error_location.below(&["headers"]),
        ));
    }

    let body = template_value(&format.error.body, &body_location, refusals);

    if !template_writes_slot(&format.error.body, CODE_SLOT) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FormatErrorCodeless,
            "An error body that writes no code",
            &body_location,
        ));
    }

    let code_members = code_member_names(&format.error.body);
    let code_member = if code_members.contains(&CODE_MEMBER) {
        CODE_MEMBER
    } else {
        code_members.first().copied().unwrap_or(CODE_MEMBER)
    };
    let merges_params = matches!(
        &format.error.body,
        Template::Object(object)
            if object.merge.as_ref().is_some_and(|slot| slot.as_str() == PARAMS_SLOT)
    );

    SourceValue::object([
        ("media", SourceValue::text(&format.error.media)),
        ("body", body),
        ("codeMember", SourceValue::text(code_member)),
        ("mergeParams", SourceValue::Boolean(merges_params)),
    ])
}

// The names of the object members of `body` whose value is the `code` slot.
fn code_member_names(body: &Template) -> Vec<&str> {
    let Template::Object(object) = body else {
        return Vec::new();
    };

    object
        .members
        .iter()
        .filter_map(|member| match &member.name {
            MemberName::Text(name) if is_slot(&member.value, CODE_SLOT) => Some(name.text.as_str()),
            _ => None,
        })
        .collect()
}
