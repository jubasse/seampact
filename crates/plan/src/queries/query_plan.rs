//! The query plan of an api over its linked client.

use seampact_ir::ContractIr;
use seampact_target::{ClientDescriptor, TargetFailure};

use super::PlannedQueries;
use crate::not_ported::front_queries_plan_not_ported;
use crate::target_options::InfiniteMode;

/// The query plan of `ir` over its linked `client`, with an infinite query for each paged query
/// whose style allows one when `infinite` is on; a paged query whose style gives no next page
/// keeps its plain query, with a `paging.infinite.skipped` warning.
///
/// # Errors
///
/// [`TargetFailure::Refused`] with every refusal at once: an operation the client has no method
/// for, two operations whose generated names collide. [`TargetFailure::Internal`] when the api's
/// name has no TypeScript identifier.
pub fn plan_queries(
    _ir: &ContractIr,
    _client: &ClientDescriptor,
    _infinite: InfiniteMode,
) -> Result<PlannedQueries, TargetFailure> {
    Err(front_queries_plan_not_ported("planQueries"))
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, reference_ir};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_query_plan_is_an_internal_failure_until_ported() -> TestResult {
        let ir = reference_ir("tasks")?;
        let client: ClientDescriptor = serde_json::from_value(json!({
            "style": "fetch",
            "errorStyle": "result",
            "exports": {
                "createClient": { "module": "client", "export": "createClient" },
                "Client": { "module": "client", "export": "Client" },
                "ContractError": { "module": "client", "export": "ContractError" },
                "CallOptions": { "module": "client", "export": "CallOptions" }
            },
            "operations": {}
        }))?;

        let Err(TargetFailure::Internal(error)) = plan_queries(&ir, &client, InfiniteMode::On)
        else {
            panic!("expected an internal failure");
        };

        assert!(error.what().starts_with("planQueries"), "{}", error.what());

        Ok(())
    }
}
