//! The route table entry of one operation, as the node-server runtime reads it (`ContractApi`).

use seampact_ir::{
    ContractIr, Direction, FieldRight, InputPolicy, Operation, OperationScope, Response, TypeUse,
};
use seampact_plan::bodies::success_envelope;
use seampact_plan::headers::response_header_entries;
use seampact_plan::paging::{page_body_template, paging_entry};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, ValidatorsDescriptor,
    refuse_inconsistent_ir, refuse_not_generated_yet,
};

use crate::access_entries::{
    ValidatorLink, access_entry, scope_source, subject_type, value_source,
};
use crate::error_entries::error_entry;
use crate::module_imports::ModuleImports;
use crate::operation_entries::{idempotency_entry, input_entry, version_header_entry};
use crate::operation_forms::refuse_operation_forms;
use crate::output_shapes::value_shape;
use crate::param_rules::{param_rule, path_param_rule, query_rule};
use crate::plan_entry_values::{
    paging_entry_value, response_header_value, success_envelope_members,
};
use crate::refusal_code;
use crate::requirement_entries::requirement_entry;
use crate::response_shape::served_response_shape;
use crate::route_table::RouteTableOptions;
use crate::route_table_source::{SourceValue, json_value};

const TABLE_SHAPE: &str = "table";

/// The entry of `operation`: its route, access, params, input, validator, responses, errors,
/// paging and cache.
///
/// A form the runtime does not serve is pushed on `refusals`; a validators link without the
/// operation's input validator is too, and the entry's validator is `null`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a response header's deprecation date that passed the calendar
/// check has no year, month and day.
pub fn route_entry(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    link: &mut ValidatorLink<'_>,
    options: &RouteTableOptions,
    refusals: &mut Vec<Refusal>,
) -> Result<SourceValue, TargetFailure> {
    refuse_operation_forms(operation, location, refusals);

    let validator_ref = link
        .validators
        .operations
        .get(operation.id.as_str())
        .map(|exports| &exports.input);

    if validator_ref.is_none() {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::LINK_VALIDATORS_OPERATION_MISSING,
            "The validators link has no input validator for this operation",
            location,
        ));
    }

    let access = access_entry(ir, operation, location, link, refusals);
    let scopes = scope_entries(ir, operation, location, refusals);
    let requires = requirement_entries(ir, operation, location, refusals);
    let field_rights = field_right_entries(ir, operation, location, refusals);
    let params = params_entry(operation, location, refusals);
    let input = input_entry(operation, location, refusals);
    let validator = validator_ref.map_or(SourceValue::Null, |reference| {
        SourceValue::Expression(
            link.imports
                .expression(&reference.module, &reference.export),
        )
    });
    let relays = operation
        .relays
        .as_ref()
        .map_or(SourceValue::Undefined, |relays| {
            SourceValue::text(format!("{}.{}", relays.api, relays.id.as_str()))
        });
    let idempotency = idempotency_entry(operation, location, refusals);
    let version_header = version_header_entry(operation, location, refusals);
    let responses = response_entries(ir, operation, location, link, options, refusals)?;
    let errors = error_entries(ir, operation, location, refusals);
    let paging = paging_entry(ir, operation, location, refusals)
        .as_ref()
        .map_or(SourceValue::Undefined, paging_entry_value);

    Ok(SourceValue::object([
        ("id", SourceValue::text(operation.id.as_str())),
        ("method", SourceValue::text(operation.method.as_str())),
        (
            "path",
            SourceValue::text(format!("{}{}", options.mount, operation.path)),
        ),
        ("safe", SourceValue::Boolean(operation.safe)),
        ("access", access),
        ("scopes", scopes),
        ("requires", requires),
        ("fieldRights", field_rights),
        ("params", params),
        ("input", input),
        ("validator", validator),
        ("relays", relays),
        ("idempotency", idempotency),
        ("versionHeader", version_header),
        ("responses", responses),
        ("errors", errors),
        ("paging", paging),
        ("cache", cache_entry(operation)),
    ]))
}

fn scope_entries(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let entries = operation
        .scopes
        .iter()
        .enumerate()
        .map(|(index, scope)| {
            scope_entry(ir, scope, &location.below_index("scopes", index), refusals)
        })
        .collect();

    SourceValue::List(entries)
}

fn scope_entry(
    ir: &ContractIr,
    scope: &OperationScope,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let errors = ir
        .scopes
        .get(scope.scope.as_str())
        .map_or(&[][..], |declaration| declaration.errors.as_slice());
    let source = scope_source(&scope.source, &location.below(&["source"]), refusals);

    SourceValue::object([
        ("scope", SourceValue::text(scope.scope.as_str())),
        ("source", source),
        (
            "errors",
            SourceValue::List(
                errors
                    .iter()
                    .map(|code| SourceValue::text(code.as_str()))
                    .collect(),
            ),
        ),
    ])
}

fn requirement_entries(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let entries = operation
        .requires
        .iter()
        .enumerate()
        .map(|(index, requirement)| {
            requirement_entry(
                ir,
                requirement,
                &location.below_index("requires", index),
                refusals,
            )
        })
        .collect();

    SourceValue::List(entries)
}

fn field_right_entries(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let entries = operation
        .field_rights
        .iter()
        .enumerate()
        .map(|(index, field_right)| {
            field_right_entry(
                ir,
                field_right,
                &location.below_index("fieldRights", index),
                refusals,
            )
        })
        .collect();

    SourceValue::List(entries)
}

// `/^\/[^/]+$/`: one member below the root.
fn is_top_level_pointer(pointer: &str) -> bool {
    pointer
        .strip_prefix('/')
        .is_some_and(|member| !member.is_empty() && !member.contains('/'))
}

fn field_right_entry(
    ir: &ContractIr,
    field_right: &FieldRight,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    if field_right.direction == Direction::Input && !is_top_level_pointer(&field_right.pointer) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::FieldRightNestedPointer,
            "An input field right below the top level",
            &location.below(&["pointer"]),
        ));
    }

    let right_id = field_right.right.as_str();
    let subject = field_right
        .subject
        .as_ref()
        .map_or(SourceValue::Undefined, |subject| {
            SourceValue::object([
                ("type", SourceValue::text(subject_type(ir, right_id))),
                (
                    "source",
                    value_source(&subject.source, &location.below(&["subject"]), refusals),
                ),
            ])
        });
    let right = ir.rights.get(right_id);
    let errors = right.map_or(&[][..], |right| right.errors.as_slice());
    let guest_enabled = field_right.direction == Direction::Output
        && right.is_some_and(|right| right.guest.is_some());

    SourceValue::object([
        (
            "direction",
            SourceValue::text(field_right.direction.as_str()),
        ),
        ("pointer", SourceValue::text(&field_right.pointer)),
        ("right", SourceValue::text(right_id)),
        ("schema", SourceValue::text(field_right.schema.as_str())),
        ("params", json_value(field_right.params.as_ref())),
        ("subject", subject),
        (
            "guest",
            if guest_enabled {
                SourceValue::Boolean(true)
            } else {
                SourceValue::Undefined
            },
        ),
        (
            "inputPolicy",
            SourceValue::optional_text(field_right.input_policy.as_ref().map(InputPolicy::as_str)),
        ),
        (
            "errors",
            SourceValue::List(
                errors
                    .iter()
                    .map(|code| SourceValue::text(code.as_str()))
                    .collect(),
            ),
        ),
    ])
}

fn params_entry(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let path = operation.params.path.iter().map(path_param_rule).collect();
    let query = operation
        .params
        .query
        .iter()
        .enumerate()
        .map(|(index, param)| {
            let wire_location = location.below(&["params", "query", &index.to_string(), "wire"]);

            query_rule(param, location, &wire_location, refusals)
        })
        .collect();
    let headers = operation
        .params
        .header
        .iter()
        .map(|param| param_rule(param, &param.name.to_lowercase()))
        .collect();

    SourceValue::object([
        ("path", SourceValue::List(path)),
        ("query", SourceValue::List(query)),
        ("headers", SourceValue::List(headers)),
    ])
}

fn response_entries(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    link: &mut ValidatorLink<'_>,
    options: &RouteTableOptions,
    refusals: &mut Vec<Refusal>,
) -> Result<SourceValue, TargetFailure> {
    let mut entries = Vec::new();

    for (index, response) in operation.responses.iter().enumerate() {
        entries.push(response_entry(
            ir,
            operation,
            (response, index),
            location,
            link,
            options,
            refusals,
        )?);
    }

    Ok(SourceValue::List(entries))
}

// `location` is the operation's; `indexed_response` is the response and its place in the list.
fn response_entry(
    ir: &ContractIr,
    operation: &Operation,
    indexed_response: (&Response, usize),
    location: &IrLocation,
    link: &mut ValidatorLink<'_>,
    options: &RouteTableOptions,
    refusals: &mut Vec<Refusal>,
) -> Result<SourceValue, TargetFailure> {
    let (response, index) = indexed_response;
    let response_location = location.below_index("responses", index);
    let shape = served_response_shape(&response.shape, &response_location, refusals)
        .map_or(SourceValue::Undefined, |shape| {
            SourceValue::text(shape.as_str())
        });
    let body = response
        .body
        .as_ref()
        .map_or(SourceValue::Undefined, |body| {
            value_shape(body, &response_location.below(&["body"]), refusals)
        });
    let item_validator = if options.with_item_validators {
        item_validator(response.body.as_ref(), link.validators, &mut link.imports)
    } else {
        SourceValue::Undefined
    };
    let table_key = if response.shape.as_str() == TABLE_SHAPE {
        table_key_property(
            operation,
            &location.below(&["resource", "idProperty"]),
            refusals,
        )
    } else {
        SourceValue::Undefined
    };
    let headers = response_header_entries(
        ir,
        operation,
        response,
        &response_location,
        &options.mount,
        refusals,
    )?
    .iter()
    .map(response_header_value)
    .collect();
    let success = success_envelope(
        ir,
        operation,
        response,
        page_body_template(ir, operation),
        refusals,
    );
    let [envelope, payload_path] = success_envelope_members(&success);

    Ok(SourceValue::object([
        ("status", SourceValue::integer(response.status)),
        ("shape", shape),
        ("body", body),
        ("itemValidator", item_validator),
        ("tableKeyProperty", table_key),
        ("headers", SourceValue::List(headers)),
        envelope,
        payload_path,
    ]))
}

/// The expression of the validator of a response's item, from the validators link: the body's
/// schema, or its items' when it is a list; absent for any other body.
fn item_validator(
    body: Option<&TypeUse>,
    validators: &ValidatorsDescriptor,
    imports: &mut ModuleImports<'_>,
) -> SourceValue {
    let item = match body {
        Some(TypeUse::Array(array)) => &*array.items,
        Some(body) => body,
        None => return SourceValue::Undefined,
    };
    let TypeUse::Ref(reference) = item else {
        return SourceValue::Undefined;
    };
    let output = validators
        .schemas
        .get(reference.schema.as_str())
        .and_then(|exports| exports.output.as_ref());

    output.map_or(SourceValue::Undefined, |output| {
        SourceValue::Expression(imports.expression(&output.module, &output.export))
    })
}

/// The id property of the item of a table response; a resource without one is pushed on
/// `refusals`, and the property is absent.
fn table_key_property(
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let id_property = operation
        .resource
        .as_ref()
        .and_then(|resource| resource.id_property.as_deref());

    if id_property.is_none() {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::OPERATION_TABLE_ID_PROPERTY_MISSING,
            "A table response whose operation's resource has no item id property",
            location,
        ));
    }

    SourceValue::optional_text(id_property)
}

fn error_entries(
    ir: &ContractIr,
    operation: &Operation,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let entries: Vec<(&str, SourceValue)> = operation
        .errors
        .iter()
        .enumerate()
        .map(|(index, error)| {
            (
                error.code.as_str(),
                error_entry(ir, error, &location.below_index("errors", index), refusals),
            )
        })
        .collect();

    SourceValue::object(entries)
}

fn cache_entry(operation: &Operation) -> SourceValue {
    let Some(cache) = &operation.cache else {
        return SourceValue::Undefined;
    };
    let cache_control: Vec<(&str, SourceValue)> = cache
        .per_caller_kind
        .iter()
        .map(|entry| {
            (
                entry.caller.as_str(),
                SourceValue::text(&entry.cache_control),
            )
        })
        .collect();
    let vary = cache.vary.iter().map(SourceValue::text).collect();

    SourceValue::object([
        ("etag", SourceValue::Boolean(cache.etag)),
        ("cacheControl", SourceValue::object(cache_control)),
        ("noStore", SourceValue::Boolean(cache.no_store)),
        ("vary", SourceValue::List(vary)),
    ])
}

#[cfg(test)]
mod tests;
