//! The classes of `seampact-hooks` the generated code names.

/// The hook an app implements to authenticate one identity.
pub const AUTHENTICATE_HOOK: &str = "io.github.jubasse.seampact.hooks.AuthenticateHook";

/// What an authenticate hook answers.
pub const AUTHENTICATE_RESULT: &str = "io.github.jubasse.seampact.hooks.AuthenticateResult";

/// What an authenticate hook receives.
pub const AUTHENTICATE_REQUEST: &str = "io.github.jubasse.seampact.hooks.AuthenticateRequest";

/// The signature a signed identity's request carries, as the hook reads it.
pub const SIGNED_REQUEST: &str = "io.github.jubasse.seampact.hooks.SignedRequest";

/// The signature the boundary parsed from a signed route's header.
pub const SIGNED_TEMPLATE_REQUEST: &str = "io.github.jubasse.seampact.hooks.SignedTemplateRequest";

/// The request as a hook sees it.
pub const REQUEST_VIEW: &str = "io.github.jubasse.seampact.hooks.RequestView";

/// The operation a request runs.
pub const OPERATION_REF: &str = "io.github.jubasse.seampact.hooks.OperationRef";
