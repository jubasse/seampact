//! Why a request does not get the reply of its operation: a refusal of the contract, or an unexpected error.

use std::error::Error;
use std::fmt;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::error_contract::ErrorContract;
use crate::issue::Issues;
use crate::request::RequestRefusal;

/// An error of the app, or of a library it uses.
pub type BoxError = Box<dyn Error + Send + Sync>;

/// What the boundary refuses by itself. Each operation says which of its codes answers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RefusalRole {
    /// A method the path does not serve, or a record that does not exist.
    NotFound,
    /// A body over the contract's limit.
    PayloadTooLarge,
    /// A body in a media type, a charset or a coding the operation does not read.
    UnsupportedMediaType,
    /// A request without the credentials the operation requires.
    Unauthenticated,
    /// A write whose only credential is a cookie, without its CSRF value.
    CsrfInvalid,
    /// A request that breaks the rules of its schemas.
    SchemaInvalid,
    /// A write without the version it changes.
    PreconditionRequired,
    /// A write whose version can match no stored one.
    PreconditionFailed,
    /// A member of the body the caller has no right to send.
    Forbidden,
    /// A request whose idempotency key belongs to one that still runs.
    IdempotencyInProgress,
    /// A request whose idempotency key belongs to a different request.
    IdempotencyKeyReused,
}

impl RefusalRole {
    /// The role as the contract names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "notFound",
            Self::PayloadTooLarge => "payloadTooLarge",
            Self::UnsupportedMediaType => "unsupportedMediaType",
            Self::Unauthenticated => "unauthenticated",
            Self::CsrfInvalid => "csrfInvalid",
            Self::SchemaInvalid => "schemaInvalid",
            Self::PreconditionRequired => "preconditionRequired",
            Self::PreconditionFailed => "preconditionFailed",
            Self::Forbidden => "forbidden",
            Self::IdempotencyInProgress => "idempotencyInProgress",
            Self::IdempotencyKeyReused => "idempotencyKeyReused",
        }
    }
}

/// The outcome of a step that ends the request early.
///
/// It names no operation: [`OperationContract::failure_reply`](crate::OperationContract::failure_reply)
/// gives its reply. `Debug` and `Display` show no parameter of a code, since one may be sensitive.
#[must_use]
pub struct Failure {
    pub(crate) cause: FailureCause,
}

pub(crate) enum FailureCause {
    /// The path is no operation's.
    UnknownRoute,
    Refused {
        role: RefusalRole,
        data: Map<String, Value>,
    },
    Declared {
        error: &'static ErrorContract,
        params: Option<Value>,
    },
    Unexpected(BoxError),
}

impl Failure {
    /// An error code of the operation, without parameters.
    pub const fn declared(error: &'static ErrorContract) -> Self {
        Self {
            cause: FailureCause::Declared {
                error,
                params: None,
            },
        }
    }

    /// An error code of the operation with its parameters; the unexpected error when they are not JSON.
    pub fn declared_with(error: &'static ErrorContract, params: &impl Serialize) -> Self {
        match serde_json::to_value(params) {
            Ok(params) => Self {
                cause: FailureCause::Declared {
                    error,
                    params: Some(params),
                },
            },
            Err(cause) => Self::unexpected(cause),
        }
    }

    /// An error the contract does not declare: the api's 500, its cause kept for the app.
    pub fn unexpected(cause: impl Into<BoxError>) -> Self {
        Self {
            cause: FailureCause::Unexpected(cause.into()),
        }
    }

    pub(crate) fn refused(role: RefusalRole, data: Map<String, Value>) -> Self {
        Self {
            cause: FailureCause::Refused { role, data },
        }
    }
}

impl From<RequestRefusal> for Failure {
    fn from(refusal: RequestRefusal) -> Self {
        match refusal {
            RequestRefusal::UnknownRoute => Self {
                cause: FailureCause::UnknownRoute,
            },
            RequestRefusal::PayloadTooLarge { limit_bytes } => Self::refused(
                RefusalRole::PayloadTooLarge,
                Map::from_iter([("limitBytes".to_owned(), Value::from(limit_bytes))]),
            ),
            RequestRefusal::UnsupportedMediaType => {
                Self::refused(RefusalRole::UnsupportedMediaType, Map::new())
            }
            RequestRefusal::Malformed(issue) => Self::from(Issues::from(issue)),
        }
    }
}

impl From<Issues> for Failure {
    fn from(issues: Issues) -> Self {
        Self::refused(
            RefusalRole::SchemaInvalid,
            Map::from_iter([("issues".to_owned(), issues.to_value())]),
        )
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.cause {
            FailureCause::UnknownRoute => formatter.write_str("no operation has this path"),
            FailureCause::Refused { role, .. } => {
                write!(formatter, "the request is refused as {}", role.as_str())
            }
            FailureCause::Declared { error, .. } => {
                write!(
                    formatter,
                    "the operation answers its error '{}'",
                    error.code
                )
            }
            FailureCause::Unexpected(_) => formatter.write_str("the operation failed"),
        }
    }
}

impl fmt::Debug for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("Failure");

        match &self.cause {
            FailureCause::UnknownRoute => shown.field("cause", &"UnknownRoute"),
            FailureCause::Refused { role, .. } => shown.field("role", role),
            FailureCause::Declared { error, .. } => shown.field("code", &error.code),
            FailureCause::Unexpected(cause) => shown.field("cause", cause),
        };

        shown.finish_non_exhaustive()
    }
}

impl Error for Failure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.cause {
            FailureCause::Unexpected(cause) => Some(cause.as_ref()),
            FailureCause::UnknownRoute
            | FailureCause::Refused { .. }
            | FailureCause::Declared { .. } => None,
        }
    }
}
