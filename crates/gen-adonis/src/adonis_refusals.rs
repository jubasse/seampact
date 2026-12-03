//! The forms the `AdonisJS` target refuses by name: a path segment its router reads as one param,
//! and a request body its strict JSON bodyparser rejects.

use seampact_ir::{ContractIr, KnownSchemaRef, KnownTypeUseRef, Operation, TypeUse};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

/// The refusals of the path and the body of `operation`, at index `index` of the IR.
pub fn adonis_refusals(ir: &ContractIr, operation: &Operation, index: usize) -> Vec<Refusal> {
    let location = IrLocation::operation_location(index, operation.id.clone());
    let mut refusals: Vec<Refusal> = Vec::new();

    if operation.path.split('/').any(is_mixed_segment) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::PathSegmentMixed,
            "A path segment that mixes a placeholder with literal text, such as '{id}:archive',",
            &location.below(&["path"]),
        ));
    }

    let body = operation.input.as_ref().map(|input| &input.schema);

    if let Some(body) = body
        && !is_strict_json_body(ir, body)
    {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::InputBodyTopLevel,
            "A request body schema other than a plain object, map or array (a union or an alias of an object included),",
            &location.below(&["input", "schema"]),
        ));
    }

    refusals
}

/// A segment with a brace that is not exactly one `{name}`.
fn is_mixed_segment(segment: &str) -> bool {
    segment.contains('{') && !is_path_param(segment)
}

/// The pattern `^\{[^}]+\}$`.
fn is_path_param(segment: &str) -> bool {
    let Some(inner) = segment
        .strip_prefix('{')
        .and_then(|after_open| after_open.strip_suffix('}'))
    else {
        return false;
    };

    !inner.is_empty() && !inner.contains('}')
}

/// A JSON body the bodyparser's strict mode accepts: an object or an array at the top level.
fn is_strict_json_body(ir: &ContractIr, body: &TypeUse) -> bool {
    let Ok(known) = KnownTypeUseRef::try_from(body) else {
        return false;
    };

    match known {
        KnownTypeUseRef::Array(_) => true,
        KnownTypeUseRef::Ref(reference) => ir
            .schemas
            .get(&reference.schema)
            .and_then(|schema| KnownSchemaRef::try_from(schema).ok())
            .is_some_and(|schema| {
                matches!(schema, KnownSchemaRef::Object(_) | KnownSchemaRef::Map(_))
            }),
        _ => false,
    }
}
