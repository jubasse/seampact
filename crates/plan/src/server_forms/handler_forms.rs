//! The forms the generated boundary validates but does not enforce, which the handler owes
//! (`HandlerForms.php`): each is named with a warning at generation, never dropped silently.
//!
//! An identity's request headers are validated as declared headers only, so the handler reads
//! them. An identity header the server would write on a response has no value a handler can
//! write, a result carrying only a body, so it is refused by name at its declaration.

use seampact_ir::ContractIr;
use seampact_target::{GenerateWarning, IrLocation, warn_left_to_handler};

use crate::headers::operation_identity_headers;
use crate::server_forms::{Delivery, Refusals};

/// The form of the warning of an identity that declares request headers.
const IDENTITY_HEADERS_FORM: &str = "identity.headers";

/// The form of the refusal of an identity header written on a response.
const IDENTITY_RESPONSE_HEADER_FORM: &str = "identity.response.header";

const IDENTITY_HEADERS_FIX: &str =
    "Read the identity headers the boundary validated in the handler.";

/// One warning per operation whose identity declares request headers.
#[must_use]
pub fn handler_form_warnings(ir: &ContractIr) -> Vec<GenerateWarning> {
    let mut warnings = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let Some(headers) = operation_identity_headers(ir, operation) else {
            continue;
        };

        if headers.request_side_uses == 0 {
            continue;
        }

        let place = IrLocation::operation_location(index, operation.id.clone()).below(&["access"]);

        warnings.push(warn_left_to_handler(
            IDENTITY_HEADERS_FORM,
            &format!("The headers of the identity '{}'", headers.identity_id),
            &place,
            IDENTITY_HEADERS_FIX,
        ));
    }

    warnings
}

/// Refuses by name each identity header an operation would write on its responses, at the
/// header's declaration.
pub(super) fn refuse_response_headers(ir: &ContractIr, refusals: &mut Refusals) {
    for operation in &ir.operations {
        let Some(headers) = operation_identity_headers(ir, operation) else {
            continue;
        };

        for header in &headers.response_side {
            let declaration = IrLocation {
                member: String::new(),
                operation: Some(operation.id.clone()),
            }
            .below(&["headers", header.header_id.as_str()]);

            refusals.waiting(
                IDENTITY_RESPONSE_HEADER_FORM,
                &format!(
                    "The response header '{}' of the identity '{}'",
                    header.name, headers.identity_id
                ),
                &declaration,
                Delivery::AfterOneZero,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::ContractIr;
    use seampact_target::TargetId;
    use seampact_target_testing::{
        TestResult, json_at_mut, json_items_at_mut, reference_ir, reference_ir_with,
    };
    use serde_json::json;

    use super::*;

    const TARGET: TargetId = TargetId::new("test");

    // The `trace` header moved to the response, and a rights-version header on the `service`
    // identity that answers on the writes.
    fn tasks_service_with_response_headers(trace_use: &str) -> TestResult<ContractIr> {
        reference_ir_with("tasksService", |document| {
            *json_at_mut(document, "/headers/trace/in")? = json!("response");
            json_at_mut(document, "/headers")?["rightsVersion"] = json!({
                "id": "rightsVersion",
                "semantic": "versionToken",
                "response": "X-Rights-Version",
                "request": "If-Rights-Version",
                "origin": { "layer": "shared", "pointer": "/headers/rightsVersion" },
            });

            let uses = json_items_at_mut(document, "/identities/service/headers")?;

            for header_use in uses.iter_mut() {
                if header_use["header"] == "trace" {
                    header_use["for"] = json!(trace_use);
                }
            }

            uses.push(json!({
                "header": "rightsVersion",
                "for": "writes",
                "required": false,
                "origin": {
                    "layer": "shared",
                    "pointer": "/identities/service/headers/rightsVersion",
                },
            }));

            Ok(())
        })
    }

    #[test]
    fn an_identity_with_headers_warns_by_name_on_each_operation_that_uses_it() -> TestResult {
        let ir = reference_ir("tasksService")?;
        let get_task_index = ir
            .operations
            .iter()
            .position(|operation| operation.id.as_str() == "getTask")
            .ok_or("the reference IR has no getTask")?;

        let warnings = handler_form_warnings(&ir);

        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, "identity.headers.handler");
        assert_eq!(
            warnings[0].member.as_deref(),
            Some(format!("/operations/{get_task_index}/access").as_str())
        );
        assert_eq!(
            warnings[0].message,
            "The headers of the identity 'service' in operation 'getTask' at /operations/0/access is not enforced by the generated boundary."
        );
        assert_eq!(warnings[0].fix, IDENTITY_HEADERS_FIX);

        Ok(())
    }

    #[test]
    fn an_identity_without_headers_does_not_warn() -> TestResult {
        assert_eq!(handler_form_warnings(&reference_ir("tasks")?), []);

        Ok(())
    }

    #[test]
    fn an_identity_with_only_response_headers_does_not_warn() -> TestResult {
        let ir = reference_ir_with("tasksService", |document| {
            for declaration in ["actorSurface", "deadline", "trace"] {
                *json_at_mut(document, &format!("/headers/{declaration}/in"))? = json!("response");
            }

            Ok(())
        })?;

        assert_eq!(handler_form_warnings(&ir), []);

        Ok(())
    }

    #[test]
    fn an_identity_header_written_on_a_response_is_refused_by_name_at_its_declaration() -> TestResult
    {
        let ir = tasks_service_with_response_headers("all")?;
        let mut refusals = Refusals::new(TARGET);

        refuse_response_headers(&ir, &mut refusals);

        let found = refusals.into_refusals();
        let members: Vec<Option<&str>> = found
            .iter()
            .map(|refusal| refusal.member.as_deref())
            .collect();

        assert_eq!(
            members,
            [Some("/headers/trace"), Some("/headers/rightsVersion")]
        );
        assert!(found.iter().all(|refusal| {
            refusal.code == "identity.response.header.unsupported"
                && refusal
                    .operation
                    .as_ref()
                    .map(seampact_ir::OperationId::as_str)
                    == Some("getTask")
        }));
        assert_eq!(
            found[1].message,
            "The response header 'X-Rights-Version' of the identity 'service' is not generated by the test target yet: no reference contract carries it, so it waits for a consumer after 1.0."
        );

        Ok(())
    }

    #[test]
    fn a_response_header_whose_for_excludes_an_operation_is_not_refused_on_it() -> TestResult {
        let ir = reference_ir_with("tasksService", |document| {
            *json_at_mut(document, "/headers/trace/in")? = json!("response");

            for header_use in json_items_at_mut(document, "/identities/service/headers")? {
                if header_use["header"] == "trace" {
                    header_use["for"] = json!("writes");
                }
            }

            Ok(())
        })?;
        let mut refusals = Refusals::new(TARGET);

        refuse_response_headers(&ir, &mut refusals);

        assert!(refusals.is_empty());

        Ok(())
    }
}
