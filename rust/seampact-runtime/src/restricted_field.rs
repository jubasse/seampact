//! Step 7 of the check order: a member of the body only some callers may send.

use serde_json::{Map, Value};

use crate::failure::{Failure, FailureCause, RefusalRole};
use crate::hook_result::Decision;
use crate::operation::OperationContract;
use crate::request::DecodedRequest;

impl DecodedRequest {
    /// Whether the body has the member at that JSON Pointer, `null` included, so that its right has to be decided.
    #[must_use]
    pub fn sends_member(&self, pointer: &str) -> bool {
        self.body()
            .filter(|body| body.is_object())
            .is_some_and(|body| body.pointer(pointer).is_some())
    }
}

impl OperationContract {
    /// Refuses a request that sends the member at `pointer` when the app's hook denies its right.
    ///
    /// # Errors
    ///
    /// The denial, whose parameters say which member it is when the contract gives its code a template under
    /// [`RefusalRole::Forbidden`], or the unexpected failure of the hook.
    pub fn check_restricted_field<Denial: Into<Failure>>(
        &self,
        pointer: &str,
        decision: Decision<Denial>,
    ) -> Result<(), Failure> {
        decision
            .into_result()
            .map_err(|failure| self.with_field_pointer(failure, pointer))
    }

    fn with_field_pointer(&self, failure: Failure, pointer: &str) -> Failure {
        let FailureCause::Declared { error, params } = failure.cause else {
            return failure;
        };

        let slots = Map::from_iter([("pointer".to_owned(), Value::from(pointer))]);
        let rendered = self.role_params(RefusalRole::Forbidden, error, &slots);

        Failure {
            cause: FailureCause::Declared {
                error,
                params: merged(params, rendered),
            },
        }
    }
}

/// The parameters of a denial, joined by those the contract's template writes, which win.
fn merged(params: Option<Value>, rendered: Option<Value>) -> Option<Value> {
    match (params, rendered) {
        (Some(Value::Object(mut members)), Some(Value::Object(written))) => {
            members.extend(written);

            Some(Value::Object(members))
        }
        (params, None) => params,
        (_, rendered) => rendered,
    }
}
