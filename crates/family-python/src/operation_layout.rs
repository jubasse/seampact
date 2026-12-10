//! The names of the operation types of an api's package on the Pydantic targets.

use indexmap::IndexMap;
use seampact_code_model::{Import, Method};

use crate::credentials_classes::CredentialsNames;

/// The names of one operation's types and handler method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationTypeNames {
    /// The handler's method on the endpoints protocol.
    pub method: String,
    /// The request: the typed input and who is calling.
    pub request: String,
    /// The typed input.
    pub input: String,
    /// The union of the answers.
    pub result: String,
    /// The typed errors.
    pub errors: String,
    /// The class of each declared success, by status.
    pub responses: IndexMap<i64, String>,
    /// The page a paged list's handler returns.
    pub page: Option<String>,
    /// The scopes the operation resolves.
    pub scopes: Option<String>,
    /// The endpoints protocol of the operation's resource.
    pub endpoints: String,
    /// The attribute of the handler factories that builds the endpoints.
    pub owner_attribute: String,
}

/// The names of an api's operation types, built by the target's layout step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationTypesLayout {
    /// The api's contract exception base.
    pub contract_error: String,
    /// The dataclass of the handler factories the placement takes, one per endpoints protocol.
    pub handler_factories: String,
    /// The protocol of the listener that hears of the api's unexpected errors.
    pub unexpected_error_listener: String,
    /// The function that places the api in an app.
    pub bind_function: String,
    /// The exception of each error code.
    pub error_classes: IndexMap<String, String>,
    /// The factory of each error code on a typed errors class.
    pub error_factories: IndexMap<String, String>,
    /// The names of each operation the target writes, by operation id.
    pub operations: IndexMap<String, OperationTypeNames>,
    /// The credentials class of each identity, by identity id.
    pub credentials: IndexMap<String, CredentialsNames>,
}

impl OperationTypesLayout {
    /// Each endpoints protocol and the attribute of the handler factories that builds it, in
    /// operation order.
    #[must_use]
    pub fn endpoints_owners(&self) -> IndexMap<&str, &str> {
        self.operations
            .values()
            .map(|names| (names.endpoints.as_str(), names.owner_attribute.as_str()))
            .collect()
    }
}

/// What a target adds to an operation's request class, such as the deadline property.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RequestAddition {
    /// The methods, written after the request's fields.
    pub methods: Vec<Method>,
    /// The imports the methods need.
    pub imports: Vec<Import>,
}
