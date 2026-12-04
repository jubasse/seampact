//! The msw target takes no option yet. Checking each request against the contract is a named form
//! that waits: asked for, it is refused as not generated yet rather than as an unknown key.

use seampact_json::JsonValue;
use seampact_target::{IrLocation, NoOptions, Refusal, Refused, parse_no_options};

use crate::refusal_code::OPTIONS_VALIDATE_REQUESTS_UNSUPPORTED;

/// The option that asks for request checking.
const REQUEST_VALIDATION_KEY: &str = "validateRequests";

/// The refusal an asked `validateRequests` gets in place of the unknown-option one.
fn request_validation_refusal() -> Refusal {
    Refusal::new(
        OPTIONS_VALIDATE_REQUESTS_UNSUPPORTED,
        "The option 'validateRequests' is not generated yet: the mock handlers answer without checking the request against the contract.",
        "Remove 'validateRequests' from the target's `options`; check the request in the test's own resolver meanwhile.",
    )
    .with_member(
        IrLocation::root()
            .below(&[REQUEST_VALIDATION_KEY])
            .member,
    )
}

/// The target's options: none, so any key is refused by name, and `validateRequests` as a form
/// that waits.
///
/// # Errors
///
/// `options.validateRequests.unsupported` for `validateRequests`, `options.unknown` for any other
/// key and `options.invalid` for options that are not an object.
pub fn parse_msw_mock_options(raw: Option<&JsonValue>) -> Result<NoOptions, Refused> {
    let Err(Refused(refusals)) = parse_no_options(raw) else {
        return Ok(NoOptions {});
    };

    let request_validation_member = request_validation_refusal().member;
    let replaced = refusals
        .into_iter()
        .map(|refusal| {
            if refusal.member == request_validation_member {
                request_validation_refusal()
            } else {
                refusal
            }
        })
        .collect();

    Err(Refused(replaced))
}

#[cfg(test)]
mod tests {
    use seampact_json::JsonObject;

    use super::*;

    fn options_with(key: &str) -> JsonValue {
        JsonValue::object([(key, JsonValue::Bool(true))])
    }

    #[test]
    fn no_options_and_an_empty_object_are_accepted() {
        assert_eq!(parse_msw_mock_options(None), Ok(NoOptions {}));
        assert_eq!(
            parse_msw_mock_options(Some(&JsonValue::Object(JsonObject::new()))),
            Ok(NoOptions {})
        );
    }

    #[test]
    fn validate_requests_is_refused_as_not_generated_yet() {
        let Err(Refused(refusals)) =
            parse_msw_mock_options(Some(&options_with("validateRequests")))
        else {
            panic!("the option should be refused");
        };

        assert_eq!(refusals, vec![request_validation_refusal()]);
        assert_eq!(refusals[0].code, "options.validateRequests.unsupported");
        assert_eq!(refusals[0].member.as_deref(), Some("/validateRequests"));
    }

    #[test]
    fn every_other_key_is_still_refused_beside_validate_requests() {
        let raw = JsonValue::object([
            ("validateRequests", JsonValue::Bool(true)),
            ("b", JsonValue::Bool(true)),
        ]);
        let Err(Refused(refusals)) = parse_msw_mock_options(Some(&raw)) else {
            panic!("the options should be refused");
        };
        let found: Vec<_> = refusals
            .iter()
            .map(|refusal| (refusal.code.as_str(), refusal.member.as_deref()))
            .collect();

        assert_eq!(
            found,
            [
                (
                    "options.validateRequests.unsupported",
                    Some("/validateRequests")
                ),
                ("options.unknown", Some("/b")),
            ]
        );
    }

    #[test]
    fn another_key_is_refused_as_unknown() {
        let Err(Refused(refusals)) = parse_msw_mock_options(Some(&options_with("baseUrl"))) else {
            panic!("the option should be refused");
        };

        assert_eq!(refusals[0].code, "options.unknown");
        assert_eq!(refusals[0].member.as_deref(), Some("/baseUrl"));
    }
}
