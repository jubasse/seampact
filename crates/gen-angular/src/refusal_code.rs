//! The literal refusal codes of the angular target, one `const` each, and their list.
//!
//! The codes of the front queries library, the plan's (`names.collision`) and `seampact_target`'s
//! are the libraries'; the target's own are the two below.

/// The `state` option is not one of the state libraries.
pub const OPTIONS_STATE_INVALID: &str = "options.state.invalid";

/// The `state` option, with the `service` artefact off: the state code calls the service.
pub const ARTEFACT_SERVICE_NEEDED: &str = "artefact.service.needed";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[OPTIONS_STATE_INVALID, ARTEFACT_SERVICE_NEEDED];
