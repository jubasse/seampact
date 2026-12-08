//! The switches every contract operation sets on its API Platform operation
//! (`OperationSwitches.php`), which turn off API Platform's own request handling: the boundary
//! reads, negotiates, deserializes and validates, and the generated processor runs for a safe
//! operation too.

/// One named argument of an API Platform operation and its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OperationSwitch {
    /// The argument's name.
    pub name: &'static str,
    /// Its value.
    pub enabled: bool,
}

/// The switches, in the order the operation writes them.
pub(crate) const SWITCHES: [OperationSwitch; 5] = [
    OperationSwitch {
        name: "read",
        enabled: false,
    },
    OperationSwitch {
        name: "write",
        enabled: true,
    },
    OperationSwitch {
        name: "contentNegotiation",
        enabled: false,
    },
    OperationSwitch {
        name: "deserialize",
        enabled: false,
    },
    OperationSwitch {
        name: "validate",
        enabled: false,
    },
];

/// Without negotiation the request format is `html`, and API Platform's Swagger UI would replace
/// the operation.
pub(crate) const EXTRA_PROPERTIES: [OperationSwitch; 1] = [OperationSwitch {
    name: "_api_disable_swagger_provider",
    enabled: true,
}];

/// The route default that carries the contract operation's id.
pub(crate) const OPERATION_DEFAULT: &str = "_seampact_operation";

/// The API Platform operation class of each contract method.
const OPERATION_CLASSES: [(&str, &str); 5] = [
    ("get", "ApiPlatform\\Metadata\\Get"),
    ("post", "ApiPlatform\\Metadata\\Post"),
    ("put", "ApiPlatform\\Metadata\\Put"),
    ("patch", "ApiPlatform\\Metadata\\Patch"),
    ("delete", "ApiPlatform\\Metadata\\Delete"),
];

/// The API Platform operation class of the contract method `method`, `None` for a method API
/// Platform has no operation for.
pub(crate) fn operation_class(method: &str) -> Option<&'static str> {
    OPERATION_CLASSES
        .iter()
        .find(|(known, _)| *known == method)
        .map(|(_, class_name)| *class_name)
}
