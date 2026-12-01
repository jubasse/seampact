//! The identity headers of an operation (grammar section 9), split by side.
//!
//! A request header reaches the handler, which owes its check (`identity.headers.handler`
//! warning). A response header has no value a handler can write: a reply carries only a body, so
//! the boundary would drop it, and it is refused by name instead.

use seampact_ir::{
    Access, ContractIr, HeaderDecl, HeaderId, HeaderSemantic, HeaderSide, HeaderUseFor, Identity,
    IdentityHeaderUse, IdentityId, Operation,
};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

/// The identity headers of an operation whose access names an identity with headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationIdentityHeaders {
    /// The identity the operation's access names.
    pub identity_id: IdentityId,
    /// How many of the identity's header uses the request carries.
    pub request_side_uses: usize,
    /// The headers the server would write on the operation's responses, in the identity's order.
    pub response_side: Vec<ResponseSideHeader>,
}

/// An identity header the server would write on a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseSideHeader {
    /// The header's declaration.
    pub header_id: HeaderId,
    /// The name it is written under: a version token's `response` name, otherwise its own.
    pub name: String,
}

/// The identity headers of the operation, or `None` when its access names no identity with
/// headers.
#[must_use]
pub fn operation_identity_headers(
    ir: &ContractIr,
    operation: &Operation,
) -> Option<OperationIdentityHeaders> {
    let identity_id = match &operation.access {
        Access::Identity(access) => &access.identity,
        Access::Optional(access) => &access.identity,
        Access::Public(_) | Access::Unknown(_) => return None,
    };
    let uses = match ir.identities.get(identity_id)? {
        Identity::Credential(identity) => &identity.headers,
        Identity::Signed(identity) => &identity.headers,
        Identity::Unknown(_) => return None,
    };

    if uses.is_empty() {
        return None;
    }

    let mut response_side: Vec<ResponseSideHeader> = Vec::new();
    let mut request_side_uses = 0;

    for header_use in uses {
        let Some(declaration) = ir
            .headers
            .get(&header_use.header)
            .filter(|declaration| is_response_side(declaration))
        else {
            request_side_uses += 1;

            continue;
        };

        if let Some(name) = response_header_name(declaration, header_use, operation) {
            response_side.push(ResponseSideHeader {
                header_id: header_use.header.clone(),
                name,
            });
        }
    }

    Some(OperationIdentityHeaders {
        identity_id: identity_id.clone(),
        request_side_uses,
        response_side,
    })
}

/// The refusals of the identity headers the server would write on a response of the operation,
/// each at its declaration.
#[must_use]
pub fn identity_response_header_refusals(ir: &ContractIr, operation: &Operation) -> Vec<Refusal> {
    let Some(headers) = operation_identity_headers(ir, operation) else {
        return Vec::new();
    };
    let operation_location = IrLocation {
        member: String::new(),
        operation: Some(operation.id.clone()),
    };

    headers
        .response_side
        .iter()
        .map(|header| {
            refuse_not_generated_yet(
                NotGeneratedForm::IdentityResponseHeader,
                &format!(
                    "The response header '{}' of the identity '{}'",
                    header.name, headers.identity_id
                ),
                &operation_location.below(&["headers", header.header_id.as_str()]),
            )
        })
        .collect()
}

fn is_response_side(declaration: &HeaderDecl) -> bool {
    declaration.semantic == HeaderSemantic::VersionToken
        || declaration.r#in == Some(HeaderSide::Response)
}

fn response_header_name(
    declaration: &HeaderDecl,
    header_use: &IdentityHeaderUse,
    operation: &Operation,
) -> Option<String> {
    if declaration.semantic == HeaderSemantic::VersionToken {
        return declaration.response.clone();
    }

    let applies = !matches!(header_use.r#for, HeaderUseFor::Reads | HeaderUseFor::Writes)
        || (header_use.r#for == HeaderUseFor::Reads) == operation.safe;

    if applies {
        declaration.name.clone()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, json_at_mut, json_items_at_mut, reference_ir_with};
    use serde_json::json;

    use super::*;

    const SAFE_OPERATION: &str = "getTask";

    fn tasks_service_with_trace_on_the_response(trace_use: &str) -> TestResult<ContractIr> {
        reference_ir_with("tasksService", |document| {
            *json_at_mut(document, "/headers/trace/in")? = json!("response");

            for header_use in json_items_at_mut(document, "/identities/service/headers")? {
                if header_use["header"] == "trace" {
                    header_use["for"] = json!(trace_use);
                }
            }

            Ok(())
        })
    }

    fn safe_operation(ir: &ContractIr) -> TestResult<&Operation> {
        ir.operations
            .iter()
            .find(|operation| operation.id.as_str() == SAFE_OPERATION)
            .ok_or_else(|| format!("the reference IR has no operation {SAFE_OPERATION}").into())
    }

    #[test]
    fn a_header_declared_in_a_response_is_refused_by_name_at_its_declaration() -> TestResult {
        let ir = tasks_service_with_trace_on_the_response("all")?;

        let refusals = identity_response_header_refusals(&ir, safe_operation(&ir)?);

        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "identity.response.header.unsupported");
        assert_eq!(refusals[0].member.as_deref(), Some("/headers/trace"));
        assert_eq!(
            refusals[0]
                .operation
                .as_ref()
                .map(seampact_ir::OperationId::as_str),
            Some(SAFE_OPERATION)
        );
        assert!(refusals[0].message.starts_with(
            "The response header 'traceparent' of the identity 'service' in operation 'getTask'"
        ));

        Ok(())
    }

    #[test]
    fn a_response_header_whose_for_excludes_the_operation_is_not_refused_on_it() -> TestResult {
        let writes = tasks_service_with_trace_on_the_response("writes")?;
        let reads = tasks_service_with_trace_on_the_response("reads")?;

        assert_eq!(
            identity_response_header_refusals(&writes, safe_operation(&writes)?),
            []
        );
        assert_eq!(
            identity_response_header_refusals(&reads, safe_operation(&reads)?).len(),
            1
        );

        Ok(())
    }

    #[test]
    fn the_request_side_uses_are_counted_and_the_response_side_ones_listed() -> TestResult {
        let ir = tasks_service_with_trace_on_the_response("all")?;

        let headers = operation_identity_headers(&ir, safe_operation(&ir)?);

        assert_eq!(
            headers,
            Some(OperationIdentityHeaders {
                identity_id: IdentityId::from_static("service"),
                request_side_uses: 2,
                response_side: vec![ResponseSideHeader {
                    header_id: HeaderId::from_static("trace"),
                    name: "traceparent".to_owned(),
                }],
            })
        );

        Ok(())
    }

    #[test]
    fn a_version_token_is_written_on_every_operation_under_its_response_name() -> TestResult {
        let ir = reference_ir_with("tasksService", |document| {
            *json_at_mut(document, "/headers/trace")? = json!({
                "id": "trace",
                "semantic": "versionToken",
                "response": "X-Version",
                "request": "If-Match",
                "origin": { "layer": "shared", "pointer": "/headers/trace" },
            });

            for header_use in json_items_at_mut(document, "/identities/service/headers")? {
                if header_use["header"] == "trace" {
                    header_use["for"] = json!("writes");
                }
            }

            Ok(())
        })?;

        let headers = operation_identity_headers(&ir, safe_operation(&ir)?);

        let names: Vec<String> = headers
            .into_iter()
            .flat_map(|headers| headers.response_side)
            .map(|header| header.name)
            .collect();
        assert_eq!(names, ["X-Version"]);

        Ok(())
    }

    #[test]
    fn a_public_operation_has_no_identity_headers() -> TestResult {
        let ir = reference_ir_with("tasksService", |document| {
            *json_at_mut(document, "/operations/0/access")? = json!({
                "kind": "public",
                "reason": "an open probe",
                "origin": { "layer": "api", "pointer": "/operations/0/access" },
            });

            Ok(())
        })?;

        assert_eq!(operation_identity_headers(&ir, safe_operation(&ir)?), None);

        Ok(())
    }

    #[test]
    fn an_identity_without_headers_has_none_either() -> TestResult {
        let ir = reference_ir_with("tasksService", |document| {
            json_items_at_mut(document, "/identities/service/headers")?.clear();

            Ok(())
        })?;

        assert_eq!(operation_identity_headers(&ir, safe_operation(&ir)?), None);

        Ok(())
    }
}
