//! The route helpers of one api on the PHP targets (`RouteHelpers.php`): the route name each
//! operation registers under, and the pieces of the path its URL builder writes.
//!
//! The classes that hold them are printed through the code model.

use seampact_ir::Operation;
use seampact_target::IrLocation;

use crate::refusal_code::PATH_PARAM_MISSING;
use crate::server_forms::Refusals;
use crate::server_forms::route_placeholder::placeholder_wire_name;

/// One piece of the path a URL builder writes, in path order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlPart {
    /// Text written as it is, never empty.
    Literal(String),
    /// A path parameter, written as one encoded segment.
    PathParam {
        /// The name of the placeholder in the path.
        wire_name: String,
        /// The parameter's index among the operation's path parameters.
        position: usize,
        /// The argument that holds its value.
        variable: String,
    },
}

/// The route name a PHP target registers for an operation, as the runtime's route name reads it.
#[must_use]
pub fn route_name(api_id: &str, operation_id: &str) -> String {
    format!("seampact.{api_id}.{operation_id}")
}

/// The pieces of `mount` and the operation's path, one [`UrlPart::PathParam`] per placeholder,
/// or `None` when a placeholder names no path parameter (refused) or its parameter yields no
/// argument name (`variable_of` answers `None`: refused with its input type).
///
/// `mount` is the entry's mount, written before every contract path; empty for none.
#[must_use]
pub fn plan_url_parts(
    operation: &Operation,
    mount: &str,
    at: &IrLocation,
    refusals: &mut Refusals,
    variable_of: impl Fn(&str) -> Option<String>,
) -> Option<Vec<UrlPart>> {
    let full_path = format!("{mount}{}", operation.path);
    let mut parts: Vec<UrlPart> = Vec::new();
    let mut literal = String::new();

    for (segment_index, segment) in full_path.split('/').enumerate() {
        if segment_index > 0 {
            literal.push('/');
        }

        let Some(wire_name) = placeholder_wire_name(segment) else {
            literal.push_str(segment);

            continue;
        };

        // A later parameter of the same name replaces the earlier one.
        let Some(position) = operation
            .params
            .path
            .iter()
            .rposition(|param| param.name == wire_name)
        else {
            refusals.inconsistent(
                PATH_PARAM_MISSING,
                &format!("The path placeholder '{segment}' names no path parameter"),
                &at.below(&["path"]),
            );

            return None;
        };
        let variable = variable_of(wire_name)?;

        push_literal(&mut parts, std::mem::take(&mut literal));
        parts.push(UrlPart::PathParam {
            wire_name: wire_name.to_owned(),
            position,
            variable,
        });
    }

    push_literal(&mut parts, literal);

    Some(parts)
}

fn push_literal(parts: &mut Vec<UrlPart>, literal: String) {
    if !literal.is_empty() {
        parts.push(UrlPart::Literal(literal));
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::ContractIr;
    use seampact_target::TargetId;
    use seampact_target_testing::{TestResult, reference_ir};

    use super::*;

    const TARGET: TargetId = TargetId::new("test");

    fn variable(wire_name: &str) -> Option<String> {
        (wire_name != "no identifier").then(|| wire_name.to_owned())
    }

    fn operation_named<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<&'ir Operation> {
        ir.operations
            .iter()
            .find(|operation| operation.id.as_str() == id)
            .ok_or_else(|| format!("the reference IR has no operation {id}").into())
    }

    #[test]
    fn the_route_name_is_the_api_and_the_operation_under_the_seampact_prefix() {
        assert_eq!(route_name("tasks", "getTask"), "seampact.tasks.getTask");
    }

    #[test]
    fn the_mount_and_the_path_split_into_literals_and_path_parameters() -> TestResult {
        let ir = reference_ir("tasks")?;
        let operation = operation_named(&ir, "getTask")?;
        let mut refusals = Refusals::new(TARGET);

        let parts = plan_url_parts(
            operation,
            "/api",
            &IrLocation::root(),
            &mut refusals,
            variable,
        );

        assert!(refusals.is_empty());
        assert_eq!(
            parts,
            Some(vec![
                UrlPart::Literal("/api/v1/channels/".to_owned()),
                UrlPart::PathParam {
                    wire_name: "channelId".to_owned(),
                    position: 0,
                    variable: "channelId".to_owned(),
                },
                UrlPart::Literal("/tasks/".to_owned()),
                UrlPart::PathParam {
                    wire_name: "taskId".to_owned(),
                    position: 1,
                    variable: "taskId".to_owned(),
                },
            ])
        );

        Ok(())
    }

    #[test]
    fn a_path_without_a_placeholder_is_one_literal() -> TestResult {
        let ir = reference_ir("tasks")?;
        let operation = operation_named(&ir, "health")?;
        let mut refusals = Refusals::new(TARGET);

        let parts = plan_url_parts(operation, "", &IrLocation::root(), &mut refusals, variable);

        assert_eq!(parts, Some(vec![UrlPart::Literal(operation.path.clone())]));

        Ok(())
    }

    #[test]
    fn a_placeholder_that_names_no_path_parameter_is_refused() -> TestResult {
        let ir = reference_ir("tasks")?;
        let mut operation = operation_named(&ir, "getTask")?.clone();
        let at = IrLocation::operation_location(0, operation.id.clone());
        let mut refusals = Refusals::new(TARGET);

        operation.path.push_str("/{missing}");

        let parts = plan_url_parts(&operation, "", &at, &mut refusals, variable);
        let found = refusals.into_refusals();

        assert_eq!(parts, None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].code, "path.param.missing");
        assert_eq!(
            found[0].message,
            "The path placeholder '{missing}' names no path parameter."
        );
        assert_eq!(found[0].member.as_deref(), Some("/operations/0/path"));

        Ok(())
    }

    #[test]
    fn a_parameter_without_an_argument_name_ends_the_plan_without_a_refusal() -> TestResult {
        let ir = reference_ir("tasks")?;
        let operation = operation_named(&ir, "getTask")?;
        let mut refusals = Refusals::new(TARGET);

        let parts = plan_url_parts(operation, "", &IrLocation::root(), &mut refusals, |_| None);

        assert_eq!(parts, None);
        assert!(refusals.is_empty());

        Ok(())
    }
}
