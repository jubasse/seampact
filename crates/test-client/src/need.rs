use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{array_at, string_at};

use crate::member_fault::member_fault;

/// What a case asks of a client that no run can give yet, so the run refuses the case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Need {
    /// JSON:API relationships and `include`.
    JsonapiInclude,
    /// A compressed request body.
    RequestCompression,
    /// A signed request.
    SignedRequest,
    /// The CSRF header of a cookie session.
    CookieCsrf,
}

/// The closed list of needs, in the order an "unknown need" message lists them.
const NEEDS: [Need; 4] = [
    Need::JsonapiInclude,
    Need::RequestCompression,
    Need::SignedRequest,
    Need::CookieCsrf,
];

impl Need {
    /// The name a case file writes, also the reason of the refusal.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::JsonapiInclude => "jsonapi-include",
            Self::RequestCompression => "request-compression",
            Self::SignedRequest => "signed-request",
            Self::CookieCsrf => "cookie-csrf",
        }
    }

    /// The needs listed at `pointer`.
    pub(crate) fn read_list(
        value: Option<&JsonValue>,
        pointer: &str,
    ) -> Result<Vec<Self>, JsonReadError> {
        let needs = array_at(value, pointer)?
            .iter()
            .enumerate()
            .map(|(index, need)| Self::read(need, &format!("{pointer}/{index}")))
            .collect::<Result<Vec<_>, _>>()?;

        if needs.is_empty() {
            return Err(member_fault(
                pointer,
                "`needs` names at least one need; leave it out otherwise",
            ));
        }

        Ok(needs)
    }

    fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let name = string_at(Some(value), pointer)?;

        NEEDS
            .into_iter()
            .find(|need| need.as_str() == name)
            .ok_or_else(|| {
                let known = NEEDS.map(Self::as_str).join(", ");

                member_fault(
                    pointer,
                    format!("unknown need '{name}'; use one of {known}"),
                )
            })
    }
}
