//! The plan of one operation: its request and success plan, every form the client cannot send or
//! read refused by name.

use seampact_ir::{
    ContractIr, HttpMethod, Idempotency, InputMediaType, Operation, OperationInput, Param,
    QueryStyle, QueryWire, QueryWireKind, Schema, TypeUse, UnionTag,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet, refuse_unknown_value_at,
};

use super::success_plan::{is_derived_not_modified, success_plans};
use super::{
    ErrorPlan, OperationPlan, PlannedOperation, QueryParamPlan, QueryParamWire, RequestHeaderPlan,
};
use crate::{
    ClientFilledHeaders, FilledIdempotency, client_filled_headers_of, query_list_wire_of,
    refuse_brackets_query_list, refuse_undeclared_error_code, refuse_undeclared_schema,
};

const SIMPLE_TYPE_KINDS: [&str; 2] = ["scalar", "enum"];

/// Where a param sits on the request, as the refusals name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ParamPlacement {
    Path,
    Header,
}

impl ParamPlacement {
    const fn name(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Header => "header",
        }
    }

    const fn form(self) -> NotGeneratedForm {
        match self {
            Self::Path => NotGeneratedForm::PathParamType,
            Self::Header => NotGeneratedForm::HeaderParamType,
        }
    }
}

/// The plan of `operation`, every form the client cannot send or read refused by name into
/// `refusals`.
pub fn plan_operation(
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> PlannedOperation {
    refuse_operation_forms(operation, location, refusals);

    let filled = client_filled_headers_of(operation);
    let idempotency = idempotency_plan(operation, &filled, location, refusals);
    let method = method_of(operation, location, refusals);
    let mut query: Vec<QueryParamPlan> = Vec::new();

    for (index, param) in operation.params.query.iter().enumerate() {
        query.extend(query_plan(
            param,
            &location.below(&["params", "query", &index.to_string()]),
            refusals,
        ));
    }

    let mut headers: Vec<RequestHeaderPlan> = Vec::new();

    for (index, param) in operation.params.header.iter().enumerate() {
        refuse_non_simple_type(
            param,
            ParamPlacement::Header,
            &location.below(&["params", "header", &index.to_string()]),
            refusals,
        );

        headers.push(RequestHeaderPlan {
            key: param.name.to_lowercase(),
            wire_name: param.name.clone(),
        });
    }

    let has_json_body = has_json_body(operation, ir, &location.below(&["input"]), refusals);
    let successes = success_plans(operation, ir, location, refusals);
    let not_modified = operation.responses.iter().any(is_derived_not_modified);
    let errors = error_plans(operation, ir, location, refusals);

    let plan = OperationPlan {
        method,
        path: operation.path.clone(),
        query,
        headers,
        has_json_body,
        idempotency,
        budget_ms: operation.budget_ms,
        deadline_header: operation.deadline_header.clone(),
        successes,
        not_modified,
        errors,
    };

    for (index, param) in operation.params.path.iter().enumerate() {
        refuse_non_simple_type(
            param,
            ParamPlacement::Path,
            &location.below(&["params", "path", &index.to_string()]),
            refusals,
        );
    }

    PlannedOperation {
        plan,
        filled_header_keys: filled.filled_header_keys,
        needs_timeout: filled.needs_timeout,
    }
}

fn refuse_operation_forms(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    if operation.deprecated.is_some() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::Deprecated,
            "A deprecated operation",
            &location.below(&["deprecated"]),
        ));
    }

    if operation
        .degradable
        .as_ref()
        .is_some_and(|degradable| degradable.header.is_some())
    {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::DegradableHeader,
            "A degraded-parts header",
            &location.below(&["degradable", "header"]),
        ));
    }
}

fn method_of(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> HttpMethod {
    if let HttpMethod::Unknown(_) = &operation.method {
        refusals.push(refuse_unknown_value_at(
            &location.below(&["method"]),
            operation.method.as_str(),
        ));
    }

    operation.method.clone()
}

fn refuse_non_simple_type(
    param: &Param,
    placement: ParamPlacement,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    let kind = param.r#type.tag();

    if SIMPLE_TYPE_KINDS.contains(&kind) {
        return;
    }

    refusals.push(refuse_not_generated_yet(
        placement.form(),
        &format!("A {} parameter of kind '{kind}'", placement.name()),
        &location.below(&["type"]),
    ));
}

/// The query param's plan; empty when the param is refused, so a refused one is left out.
fn query_plan(
    param: &Param,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<QueryParamPlan> {
    let Some(wire) = &param.wire else {
        refusals.push(seampact_target::refuse_inconsistent_ir(
            crate::refusal_code::QUERY_WIRE_MISSING,
            "A query parameter has no wire form",
            location,
        ));

        return Vec::new();
    };

    let wire_location = location.below(&["wire"]);
    let refusals_before = refusals.len();

    let Some(planned_wire) = planned_query_wire_of(wire) else {
        refusals.push(match &wire.kind {
            QueryWireKind::Boolean | QueryWireKind::Object => refuse_not_generated_yet(
                NotGeneratedForm::QueryWire,
                &format!("A '{}' query value", wire.kind),
                &wire_location.below(&["kind"]),
            ),
            _ => refuse_unknown_value_at(&wire_location.below(&["kind"]), wire.kind.as_str()),
        });

        return Vec::new();
    };

    match &wire.style {
        QueryStyle::Form => {}
        QueryStyle::DeepObject => refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::QueryStyle,
            &format!("A '{}' query style", wire.style),
            &wire_location.below(&["style"]),
        )),
        QueryStyle::Unknown(_) => refusals.push(refuse_unknown_value_at(
            &wire_location.below(&["style"]),
            wire.style.as_str(),
        )),
    }

    if wire.kind == QueryWireKind::List && wire.brackets {
        refusals.push(refuse_brackets_query_list(&wire_location));
    }

    if refusals.len() > refusals_before {
        return Vec::new();
    }

    vec![QueryParamPlan {
        name: param.name.clone(),
        wire: planned_wire,
    }]
}

/// The wire form the client plans for `wire`'s kind, `None` for a kind it does not send.
fn planned_query_wire_of(wire: &QueryWire) -> Option<QueryParamWire> {
    match wire.kind {
        QueryWireKind::Text => Some(QueryParamWire::Text),
        QueryWireKind::Number => Some(QueryParamWire::Number),
        QueryWireKind::List => Some(QueryParamWire::List(query_list_wire_of(wire))),
        _ => None,
    }
}

fn has_json_body(
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> bool {
    let Some(input) = &operation.input else {
        return false;
    };

    let media_location = location.below(&["media"]);

    match &input.media {
        InputMediaType::ApplicationJson => {}
        InputMediaType::ApplicationXWwwFormUrlencoded | InputMediaType::MultipartFormData => {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::InputMedia,
                &format!("A '{}' body", input.media),
                &media_location,
            ));
        }
        InputMediaType::Unknown(_) => {
            refusals.push(refuse_unknown_value_at(
                &media_location,
                input.media.as_str(),
            ));
        }
    }

    refuse_header_tagged_union(input, ir, location, refusals);

    true
}

fn refuse_header_tagged_union(
    input: &OperationInput,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    let TypeUse::Ref(reference) = &input.schema else {
        return;
    };

    let Some(Schema::Union(union)) = ir.schemas.get(reference.schema.as_str()) else {
        return;
    };

    if !matches!(union.tag, UnionTag::Header(_)) {
        return;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::InputUnionHeaderTag,
        "A request body chosen by a header",
        &location.below(&["schema"]),
    ));
}

fn idempotency_plan(
    operation: &Operation,
    filled: &ClientFilledHeaders,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<FilledIdempotency> {
    let idempotency = operation.idempotency.as_ref()?;

    if matches!(idempotency, Idempotency::Exempt(_)) {
        return None;
    }

    let Some(filled_idempotency) = &filled.idempotency else {
        refusals.push(refuse_unknown_value_at(
            &location.below(&["idempotency", "kind"]),
            idempotency.tag(),
        ));

        return None;
    };

    Some(filled_idempotency.clone())
}

fn error_plans(
    operation: &Operation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<ErrorPlan> {
    let mut plans: Vec<ErrorPlan> = Vec::new();

    for (index, error) in operation.errors.iter().enumerate() {
        let Some(declaration) = ir.errors.get(error.code.as_str()) else {
            refusals.push(refuse_undeclared_error_code(
                error.code.as_str(),
                &location.below(&["errors", &index.to_string(), "code"]),
            ));

            continue;
        };

        let status = declaration.http.status;

        let Some(params_schema) = &declaration.params else {
            plans.push(ErrorPlan {
                code: error.code.clone(),
                status,
                params: None,
            });

            continue;
        };

        let params = params_members(
            params_schema.as_str(),
            ir,
            &IrLocation::root().below(&["errors", error.code.as_str(), "params"]),
            refusals,
        );

        if let Some(params) = params {
            plans.push(ErrorPlan {
                code: error.code.clone(),
                status,
                params: Some(params),
            });
        }
    }

    plans
}

fn params_members(
    schema_id: &str,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<Vec<String>> {
    let Some(schema) = ir.schemas.get(schema_id) else {
        refusals.push(refuse_undeclared_schema(schema_id, location));

        return None;
    };

    let Schema::Object(object) = schema else {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ErrorParamsShape,
            &format!("Error params of kind '{}'", schema.tag()),
            location,
        ));

        return None;
    };

    Some(
        object
            .properties
            .iter()
            .map(|property| property.name.clone())
            .collect(),
    )
}
