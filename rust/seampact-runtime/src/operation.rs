//! What the contract says of an api and of its operations, and the reply of a request that fails.

use serde_json::{Map, Value};

use crate::error_contract::{ErrorContract, ErrorFormat};
use crate::failure::{BoxError, Failure, FailureCause, RefusalRole};
use crate::headers::Headers;
use crate::path_template;
use crate::reply::Reply;
use crate::template::{AbsentMember, Template};

const NOT_FOUND_STATUS: u16 = 404;

/// What the operations of an api share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ApiContract {
    pub(crate) id: &'static str,
    base_paths: &'static [&'static str],
    error_format: &'static ErrorFormat,
    internal_error: &'static ErrorContract,
    not_found: Option<&'static ErrorContract>,
}

impl ApiContract {
    /// An api with its id, the prefixes of its paths, its error format and the code of its 500.
    #[must_use]
    pub const fn new(
        id: &'static str,
        base_paths: &'static [&'static str],
        error_format: &'static ErrorFormat,
        internal_error: &'static ErrorContract,
    ) -> Self {
        Self {
            id,
            base_paths,
            error_format,
            internal_error,
            not_found: None,
        }
    }

    /// The same api with the code that answers a path no operation has.
    #[must_use]
    pub const fn with_not_found(mut self, error: &'static ErrorContract) -> Self {
        self.not_found = Some(error);

        self
    }

    /// The 404 of a path under the api's prefixes that no route serves; none for a path of the app.
    #[must_use]
    pub fn not_served(&self, raw_path: &str) -> Option<Reply> {
        path_template::is_under_base_path(raw_path, self.base_paths)
            .then(|| not_found_reply(self.error_format, self.not_found))
    }
}

/// The code an operation answers a refusal with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RefusalContract {
    role: RefusalRole,
    error: &'static ErrorContract,
    params: Option<Template>,
}

impl RefusalContract {
    /// A refusal and its code, which takes no parameters.
    #[must_use]
    pub const fn new(role: RefusalRole, error: &'static ErrorContract) -> Self {
        Self {
            role,
            error,
            params: None,
        }
    }

    /// The same with the template of the code's parameters.
    ///
    /// It reads `limitBytes` on [`RefusalRole::PayloadTooLarge`], and on [`RefusalRole::SchemaInvalid`]
    /// `issues`, each with `in`, `pointer` and `rule`. On [`RefusalRole::Forbidden`] it reads `pointer`, the member
    /// refused; there the app's denial chooses the code, and the template serves the denial of that code only.
    #[must_use]
    pub const fn with_params(mut self, template: Template) -> Self {
        self.params = Some(template);

        self
    }

    fn params(&self, data: &Map<String, Value>) -> Option<Value> {
        Some(self.params?.render(data, AbsentMember::Omitted))
    }
}

/// What the contract says of an operation's errors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OperationContract {
    pub(crate) api: &'static ApiContract,
    pub(crate) id: &'static str,
    error_format: &'static ErrorFormat,
    refusals: &'static [RefusalContract],
    pub(crate) version_header: Option<&'static str>,
}

impl OperationContract {
    /// An operation of an api, with its error format and the codes of the boundary's own refusals.
    #[must_use]
    pub const fn new(
        api: &'static ApiContract,
        id: &'static str,
        error_format: &'static ErrorFormat,
        refusals: &'static [RefusalContract],
    ) -> Self {
        Self {
            api,
            id,
            error_format,
            refusals,
            version_header: None,
        }
    }

    /// The same on a write that says in a request header which version it changes.
    #[must_use]
    pub const fn with_version_header(mut self, name: &'static str) -> Self {
        self.version_header = Some(name);

        self
    }

    /// The 404 of a method the operation's path does not serve.
    pub fn method_not_served(&self) -> Reply {
        let not_found = self.refusal(RefusalRole::NotFound);

        not_found_reply(self.error_format, not_found.map(|refusal| refusal.error))
    }

    /// The reply of a failure, in the operation's error format.
    pub fn failure_reply(&self, failure: Failure) -> FailureReply {
        let (error, params) = match failure.cause {
            FailureCause::UnknownRoute => {
                return FailureReply::expected(not_found_reply(
                    self.api.error_format,
                    self.api.not_found,
                ));
            }
            FailureCause::Refused { role, data } => match self.refusal(role) {
                Some(refusal) => (refusal.error, refusal.params(&data)),
                None => return self.unexpected_reply(self.unbound(role)),
            },
            FailureCause::Declared { error, params } => (error, params),
            FailureCause::Unexpected(cause) => return self.unexpected_reply(cause),
        };

        if let Some(parameter) = error.missing_parameter(params.as_ref()) {
            return self.unexpected_reply(self.incomplete(error, parameter));
        }

        FailureReply::expected(self.error_format.reply(error, params))
    }

    /// What the template of `role` writes for a refusal the app's own `error` answers.
    pub(crate) fn role_params(
        &self,
        role: RefusalRole,
        error: &ErrorContract,
        data: &Map<String, Value>,
    ) -> Option<Value> {
        self.refusals
            .iter()
            .find(|refusal| refusal.role == role && refusal.error.code == error.code)?
            .params(data)
    }

    fn refusal(&self, role: RefusalRole) -> Option<&RefusalContract> {
        self.refusals.iter().find(|refusal| refusal.role == role)
    }

    fn unbound(&self, role: RefusalRole) -> BoxError {
        let (id, role) = (self.id, role.as_str());

        format!("operation '{id}' declares no {role} code").into()
    }

    fn incomplete(&self, error: &ErrorContract, parameter: &str) -> BoxError {
        let (id, code) = (self.id, error.code);

        format!(
            "operation '{id}' answers its error '{code}' without the required parameter '{parameter}'. Fill the \
             parameters of the error."
        )
        .into()
    }

    fn unexpected_reply(&self, cause: BoxError) -> FailureReply {
        FailureReply {
            reply: self.error_format.reply(self.api.internal_error, None),
            unexpected: Some(cause),
        }
    }
}

/// The code without parameters: the request names no more. A bare 404 when the contract has no code for it.
fn not_found_reply(format: &ErrorFormat, error: Option<&ErrorContract>) -> Reply {
    match error {
        Some(error) => format.reply(error, None),
        None => Reply::new(NOT_FOUND_STATUS, Headers::new(), Vec::new()),
    }
}

/// The reply of a failure, and its cause when it is one the contract does not declare.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct FailureReply {
    /// The reply to send.
    pub reply: Reply,
    /// The cause of a 500, for the app's hook or the log. The reply never shows it.
    pub unexpected: Option<BoxError>,
}

impl FailureReply {
    const fn expected(reply: Reply) -> Self {
        Self {
            reply,
            unexpected: None,
        }
    }
}
