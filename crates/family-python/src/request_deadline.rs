//! The `deadline` property of a generated `<Op>Request` on an operation that reads a deadline
//! header: the instant the caller stops waiting, read from the header its input already holds,
//! so every target fills it alike and the handler asks it for the time left.

use indexmap::IndexMap;
use seampact_code_model::{Attribute, Expression, Method, Statement, TypeUse, this_member};
use seampact_ir::{ContractIr, KnownTypeUseRef, Operation, Param, ScalarType};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::class_parts::call;
use crate::module_imports::module_import;
use crate::operation_layout::{OperationTypesLayout, RequestAddition};
use crate::python_names::member_identifier;

const DEADLINE_MODULE: &str = "seampact.codegen.runtime.deadline";
const DEADLINE_ALIAS: &str = "_deadline";
const DATE_TIME_FORMAT: &str = "date-time";
const DEADLINE_HEADER_MEMBER: &str = "deadlineHeader";

/// The addition of each operation of `layout` that reads a deadline header, by operation id.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn deadline_additions(
    ir: &ContractIr,
    layout: &OperationTypesLayout,
    refusals: &mut Refusals,
) -> Result<IndexMap<String, RequestAddition>, TargetFailure> {
    let mut additions = IndexMap::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        if !layout.operations.contains_key(operation.id.as_str()) {
            continue;
        }

        let at = IrLocation::operation_location(index, operation.id.clone());

        if let Some(addition) = deadline_addition(operation, &at, refusals)? {
            additions.insert(operation.id.to_string(), addition);
        }
    }

    Ok(additions)
}

/// What the request class of `operation` gains: its `deadline` property, or `None` when the
/// operation reads no deadline header or the header is refused.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the IR should not hold.
pub fn deadline_addition(
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<RequestAddition>, TargetFailure> {
    let Some(header) = &operation.deadline_header else {
        return Ok(None);
    };
    let header_at = at.below(&[DEADLINE_HEADER_MEMBER]);
    let Some(param) = operation
        .params
        .header
        .iter()
        .find(|param| &param.name == header)
    else {
        refusals.inconsistent(
            "deadline.header.missing",
            &format!(
                "The deadline header '{header}' of operation '{}' is not one of its header parameters",
                operation.id
            ),
            &header_at,
        );

        return Ok(None);
    };
    let Some(attribute) = member_identifier(&param.name, None)? else {
        refusals.inconsistent(
            "name.segment.missing",
            &format!("The deadline header '{header}' has no name segment"),
            &header_at,
        );

        return Ok(None);
    };
    let value = Expression::Member {
        target: Box::new(this_member("input")),
        name: "headers".to_owned(),
    };
    let value = Expression::Member {
        target: Box::new(value),
        name: attribute,
    };

    let Some(read) = deadline_read(param, value) else {
        refusals.waiting(
            "deadline.header.type",
            &format!("A deadline header '{header}' typed other than a plain string or a date-time"),
            &header_at,
            Delivery::Consumer,
        );

        return Ok(None);
    };

    Ok(Some(RequestAddition {
        methods: vec![deadline_property(header, read)],
        imports: vec![module_import(DEADLINE_MODULE, DEADLINE_ALIAS)],
    }))
}

fn deadline_property(header: &str, read: Expression) -> Method {
    Method {
        doc: vec![format!(
            "When the caller stops waiting, from its '{header}' header; None when it sent none."
        )],
        attributes: vec![Attribute {
            name: "property".to_owned(),
            arguments: Vec::new(),
        }],
        returns: Some(TypeUse::named(&format!("{DEADLINE_ALIAS}.RequestDeadline")).nullable()),
        body: Some(vec![Statement::Return(Some(read))]),
        ..Method::new("deadline")
    }
}

// The expression reading the deadline from the header's value: its text parsed, or its
// date-time wrapped as the input already decoded it; `None` for another type.
fn deadline_read(param: &Param, value: Expression) -> Option<Expression> {
    let Ok(KnownTypeUseRef::Scalar(type_use)) = KnownTypeUseRef::try_from(&param.r#type) else {
        return None;
    };

    if type_use.r#type != ScalarType::String || type_use.scalar.is_some() {
        return None;
    }

    match type_use.format.as_deref() {
        None => Some(call(
            &format!("{DEADLINE_ALIAS}.sent_deadline"),
            vec![value],
        )),
        Some(DATE_TIME_FORMAT) => Some(Expression::Conditional {
            condition: Box::new(Expression::IsNull(Box::new(value.clone()))),
            then: Box::new(Expression::Null),
            otherwise: Box::new(call(
                &format!("{DEADLINE_ALIAS}.RequestDeadline"),
                vec![value],
            )),
        }),
        Some(_) => None,
    }
}
