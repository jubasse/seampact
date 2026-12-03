//! The refusal of a client the front queries are not generated over yet.

use seampact_plan::target_options::FrontErrors;
use seampact_target::{ClientErrorStyle, IrLocation, Refusal};

use crate::refusal_code;

/// The refusals of `errors` over a client whose declared errors come back as `error_style`: none
/// for a client that returns them; for one that throws them, `errors: data` cannot return what
/// the client throws, and the per-operation error types are not in its link.
#[must_use]
pub fn refuse_unsupported_client_error_style(
    errors: FrontErrors,
    error_style: ClientErrorStyle,
) -> Vec<Refusal> {
    if error_style != ClientErrorStyle::Throw {
        return Vec::new();
    }

    if errors == FrontErrors::Data {
        return vec![
            Refusal::new(
                refusal_code::OPTIONS_ERRORS_UNSUPPORTED,
                "The option 'errors: data' returns declared errors as data, but the linked client throws them (errorStyle: throw).",
                "Link a client with 'errorStyle: result', or drop 'errors: data'.",
            )
            .with_member(IrLocation::root().below(&["errors"]).member),
        ];
    }

    vec![
        Refusal::new(
            refusal_code::LINK_CLIENT_ERROR_STYLE_UNSUPPORTED,
            "A client linked with 'errorStyle: throw' is not generated over yet: its per-operation error types are not in the client link.",
            "Link a client with 'errorStyle: result' (the default); the queries still throw its declared errors as a ContractError.",
        )
        .with_member(""),
    ]
}
