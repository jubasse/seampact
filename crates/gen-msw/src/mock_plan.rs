//! What the generated handlers tell the runtime about one operation (the runtime's `MockPlan`
//! type checks the generated value): where it answers, how each declared success and error is
//! written on the wire, and its example.

use indexmap::IndexMap;
use seampact_ir::{ContractIr, Operation, WireFormat};
use seampact_json::{JsonObject, JsonValue};
use seampact_plan::client::PlannedOperation;
use seampact_target::{IrLocation, Refusal, TargetFailure, refuse_inconsistent_ir};

use crate::error_writings::{ErrorAttachment, error_attachments};
use crate::mock_path::{mock_path_of, shadowing_sibling_paths};
use crate::success_writing::{SuccessWriting, success_writing};

const NOT_MODIFIED: i64 = 304;
const ITEMS_SLOT: &str = "items";

/// The example an operation answers by default.
#[derive(Debug, Clone, PartialEq)]
pub struct MockExample {
    /// The example's name.
    pub name: String,
    /// The status it answers.
    pub status: i64,
    /// The body it answers.
    pub value: JsonValue,
}

/// What the generated handlers tell the runtime about one operation.
#[derive(Debug, Clone, PartialEq)]
pub struct MockPlan {
    /// The operation id.
    pub operation: String,
    /// The member of `Mocks` that holds the operation's handlers.
    pub member: String,
    /// The operation's method as the IR writes it.
    pub method: String,
    /// The contract path, as messages name it.
    pub route: String,
    /// The MSW path.
    pub path: String,
    /// The MSW paths of the more specific same-method siblings, whose requests the handler lets
    /// through.
    pub shadowed_by: Vec<String>,
    /// The operation's wire format id.
    pub format: String,
    /// How each declared success is written.
    pub successes: Vec<SuccessWriting>,
    /// The declared errors, by code.
    pub errors: IndexMap<String, ErrorAttachment>,
    /// The example the handler answers by default.
    pub example: Option<MockExample>,
}

/// The first example of `operation` that answers a success: not a request example, not an error's.
pub fn default_example_of(operation: &Operation) -> Option<MockExample> {
    for (name, example) in &operation.examples {
        let Some(status) = example.status else {
            continue;
        };

        if example.request == Some(true) || example.error.is_some() {
            continue;
        }

        return Some(MockExample {
            name: name.clone(),
            status,
            value: example.value.clone(),
        });
    }

    None
}

/// The plan of `operation`: its successes written by the contract's wire format, its errors, and
/// its example wrapped as a page when the success is one.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a path [`mock_path_of`] cannot write.
pub fn mock_plan_of(
    operation: &Operation,
    member: &str,
    planned: &PlannedOperation,
    ir: &ContractIr,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Result<MockPlan, TargetFailure> {
    let mut successes: Vec<SuccessWriting> = planned
        .plan
        .successes
        .iter()
        .flat_map(|success| success_writing(success, operation, ir, location, refusals))
        .collect();
    let example = page_wrapped_example(default_example_of(operation), &successes);

    if planned.plan.not_modified {
        successes.push(SuccessWriting::Empty {
            status: NOT_MODIFIED,
        });
    }

    Ok(MockPlan {
        operation: operation.id.as_str().to_owned(),
        member: member.to_owned(),
        method: planned.plan.method.as_str().to_owned(),
        route: operation.path.clone(),
        path: mock_path_of(&operation.path)?,
        shadowed_by: shadowing_sibling_paths(operation, ir)?,
        format: operation.format.as_str().to_owned(),
        successes,
        errors: error_attachments(operation, planned),
        example,
    })
}

/// A list example answered as a page is the page's items: the example takes the body's `items`
/// member.
fn page_wrapped_example(
    example: Option<MockExample>,
    successes: &[SuccessWriting],
) -> Option<MockExample> {
    let example = example?;
    let writing = successes
        .iter()
        .find(|success| success.status() == example.status);

    let is_page = matches!(writing, Some(SuccessWriting::Page { .. }));

    if !is_page || !matches!(example.value, JsonValue::Array(_)) {
        return Some(example);
    }

    Some(MockExample {
        value: JsonValue::Object(JsonObject::from_members([(ITEMS_SLOT, example.value)])),
        ..example
    })
}

/// The format of `operation`, `None` when the IR does not declare it.
pub fn format_of<'ir>(ir: &'ir ContractIr, operation: &Operation) -> Option<&'ir WireFormat> {
    ir.formats.get(operation.format.as_str())
}

/// The refusal of an operation the types link has no types for.
pub fn refuse_missing_types(location: &IrLocation) -> Refusal {
    refuse_inconsistent_ir(
        seampact_plan::refusal_code::LINK_TYPES_OPERATION_MISSING,
        "The types link has no types for this operation",
        location,
    )
}

#[cfg(test)]
mod tests {
    use seampact_ir::OperationExample;
    use seampact_target_testing::{TestResult, reference_ir};

    use super::*;

    fn example_of_status(
        status: Option<i64>,
        request: Option<bool>,
        error: Option<&str>,
    ) -> OperationExample {
        OperationExample {
            status,
            request,
            error: error.map(|code| seampact_ir::ErrorCode::new(code.to_owned())),
            value: JsonValue::Object(JsonObject::new()),
        }
    }

    #[test]
    fn the_default_example_is_the_first_success_example() -> TestResult {
        let ir = reference_ir("tasks")?;
        let search_tasks = ir
            .operations
            .iter()
            .find(|operation| operation.id.as_str() == "searchTasks")
            .ok_or("the reference contract has no searchTasks")?;

        assert_eq!(
            default_example_of(search_tasks).map(|example| example.name),
            Some("firstPage".to_owned())
        );

        Ok(())
    }

    #[test]
    fn a_request_example_and_an_error_example_are_never_the_default() -> TestResult {
        let ir = reference_ir("tasks")?;
        let mut operation = ir
            .operations
            .first()
            .ok_or("the reference contract has no operation")?
            .clone();

        operation.examples = seampact_ir::IrMap::new();
        operation.examples.insert(
            "asked".to_owned(),
            example_of_status(Some(200), Some(true), None),
        );
        operation.examples.insert(
            "refused".to_owned(),
            example_of_status(Some(404), None, Some("api.not_found")),
        );
        operation
            .examples
            .insert("unstated".to_owned(), example_of_status(None, None, None));

        assert_eq!(default_example_of(&operation), None);

        operation.examples.insert(
            "answered".to_owned(),
            example_of_status(Some(200), Some(false), None),
        );

        assert_eq!(
            default_example_of(&operation).map(|example| example.name),
            Some("answered".to_owned())
        );

        Ok(())
    }

    fn items_example(status: i64) -> MockExample {
        MockExample {
            name: "firstPage".to_owned(),
            status,
            value: JsonValue::Array(vec![JsonValue::text("t1")]),
        }
    }

    fn page_success(status: i64) -> SuccessWriting {
        SuccessWriting::Page {
            status,
            media: "application/json".to_owned(),
            items: Vec::new(),
            facts: Vec::new(),
        }
    }

    #[test]
    fn a_list_example_answered_as_a_page_is_the_items_of_the_page_body() {
        let wrapped = page_wrapped_example(Some(items_example(200)), &[page_success(200)]);

        assert_eq!(
            wrapped.map(|example| example.value),
            Some(JsonValue::object([(
                "items",
                JsonValue::Array(vec![JsonValue::text("t1")])
            )]))
        );
    }

    #[test]
    fn an_example_of_another_status_or_shape_is_left_as_written() {
        let other_status = page_wrapped_example(Some(items_example(200)), &[page_success(201)]);
        let payload = page_wrapped_example(
            Some(items_example(200)),
            &[SuccessWriting::Empty { status: 200 }],
        );
        let not_a_list = MockExample {
            value: JsonValue::text("x"),
            ..items_example(200)
        };

        assert_eq!(other_status, Some(items_example(200)));
        assert_eq!(payload, Some(items_example(200)));
        assert_eq!(
            page_wrapped_example(Some(not_a_list.clone()), &[page_success(200)]),
            Some(not_a_list)
        );
        assert_eq!(page_wrapped_example(None, &[page_success(200)]), None);
    }
}
