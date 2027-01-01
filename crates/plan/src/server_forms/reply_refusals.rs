//! The parts of a success the server's reply leaves no place for: a shape or a media type it does not write, a body
//! that is missing, and a header the server writes itself or that is no text.

use seampact_ir::{Response, ResponseHeader, ResponseShape};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use crate::JSON_MEDIA_TYPE;
use crate::refusal_code::RESPONSE_BODY_MISSING;
use crate::server_forms::{Delivery, Refusals};

/// The end of a media type whose body is JSON (RFC 6839).
const JSON_SUFFIX: &str = "+json";
const CONTENT_TYPE_HEADER: &str = "content-type";
/// The headers that frame a message, which the HTTP server writes.
pub(crate) const FRAMING_HEADERS: [&str; 3] = ["content-length", "transfer-encoding", "connection"];

/// Refuses `header`, declared by `response`, when the reply already has it: a handler's value would be a second one.
pub fn refuse_server_header(
    response: &Response,
    header: &ResponseHeader,
    at: &IrLocation,
    refusals: &mut Refusals,
) {
    let name = header.name.to_ascii_lowercase();
    let is_media = name == CONTENT_TYPE_HEADER && has_json_body(response);

    if is_media || FRAMING_HEADERS.contains(&name.as_str()) {
        let description = format!(
            "The response header '{}', which the server writes itself,",
            header.name
        );

        refusals.add_at_free_places(vec![refuse_not_generated_yet(
            NotGeneratedForm::ResponseHeader,
            &description,
            at,
        )]);
    }
}

/// Refuses the shape of `response`, which is at `at`, when no reply writes it: a page, a file, a redirect, or a shape
/// this revision does not know.
pub fn refuse_unwritten_shape(response: &Response, at: &IrLocation, refusals: &mut Refusals) {
    let shape_at = at.below(&["shape"]);

    match &response.shape {
        ResponseShape::Empty | ResponseShape::Item | ResponseShape::List | ResponseShape::Table => {
        }
        ResponseShape::Page | ResponseShape::Binary | ResponseShape::Redirect => {
            refusals.waiting(
                "response.shape",
                &format!("A '{}' response", response.shape),
                &shape_at,
                Delivery::Consumer,
            );
        }
        ResponseShape::Unknown(unknown) => refusals.unknown_value(&shape_at, unknown.as_str()),
    }
}

/// Refuses `response`, which is at `at`, for the body its shape asks and it lacks.
pub fn refuse_missing_body(response: &Response, at: &IrLocation, refusals: &mut Refusals) {
    refusals.inconsistent(
        RESPONSE_BODY_MISSING,
        &format!("The '{}' response has no body", response.shape),
        at,
    );
}

/// Refuses `header`, which is at `at`, for a type the server does not write as text.
pub fn refuse_header_type(header: &ResponseHeader, at: &IrLocation, refusals: &mut Refusals) {
    refusals.waiting(
        "response.header.type",
        &format!(
            "The response header '{}', which is no text, integer or boolean,",
            header.name
        ),
        &at.below(&["type"]),
        Delivery::Consumer,
    );
}

/// Refuses the media type of the body of `response`, which is at `at`, when it is not JSON.
pub fn refuse_unwritten_media(response: &Response, at: &IrLocation, refusals: &mut Refusals) {
    let media = response.media.as_deref().unwrap_or("missing");

    if media != JSON_MEDIA_TYPE && !media.ends_with(JSON_SUFFIX) {
        refusals.waiting(
            "response.media",
            &format!("A '{media}' response body"),
            &at.below(&["media"]),
            Delivery::Consumer,
        );
    }
}

/// Whether the server writes the body of `response` as JSON; a shape that is refused has no body to write.
fn has_json_body(response: &Response) -> bool {
    match &response.shape {
        ResponseShape::Item | ResponseShape::List | ResponseShape::Table => response.body.is_some(),
        ResponseShape::Empty
        | ResponseShape::Page
        | ResponseShape::Binary
        | ResponseShape::Redirect
        | ResponseShape::Unknown(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use seampact_target::TargetId;
    use seampact_target_testing::{TestResult, reference_ir_with};

    use super::*;

    const TARGET: TargetId = TargetId::new("test");

    /// A response of the reference contract with a JSON body, and one of its headers.
    fn response_and_header() -> TestResult<(Response, ResponseHeader)> {
        let ir = reference_ir_with("tasks", |_| Ok(()))?;
        let responses: Vec<&Response> = ir
            .operations
            .iter()
            .flat_map(|operation| &operation.responses)
            .collect();
        let response = responses
            .iter()
            .find(|response| response.shape == ResponseShape::Item)
            .ok_or("the reference IR has no 'item' response")?;
        let header = responses
            .iter()
            .find_map(|response| response.headers.first())
            .ok_or("the reference IR has no response header")?;

        Ok(((*response).clone(), header.clone()))
    }

    fn header_messages(response: &Response, header: &ResponseHeader, name: &str) -> Vec<String> {
        let mut refusals = Refusals::new(TARGET);
        let header = ResponseHeader {
            name: name.to_owned(),
            ..header.clone()
        };

        refuse_server_header(response, &header, &IrLocation::root(), &mut refusals);

        refusals
            .into_refusals()
            .into_iter()
            .map(|refusal| refusal.message)
            .collect()
    }

    #[test]
    fn a_framing_header_is_refused_in_any_case_and_an_app_header_is_not() -> TestResult {
        let (response, header) = response_and_header()?;

        for name in ["Content-Length", "transfer-encoding", "CONNECTION"] {
            let messages = header_messages(&response, &header, name);

            assert_eq!(messages.len(), 1, "header {name}");
            assert!(
                messages[0].starts_with(&format!(
                    "The response header '{name}', which the server writes itself,"
                )),
                "message {}",
                messages[0]
            );
        }

        assert_eq!(
            header_messages(&response, &header, "x-total"),
            Vec::<String>::new()
        );

        Ok(())
    }

    #[test]
    fn a_content_type_is_refused_only_beside_a_json_body() -> TestResult {
        let (mut response, header) = response_and_header()?;

        assert_eq!(header_messages(&response, &header, "Content-Type").len(), 1);

        response.shape = ResponseShape::Empty;
        response.body = None;

        assert_eq!(
            header_messages(&response, &header, "Content-Type"),
            Vec::<String>::new()
        );

        Ok(())
    }

    #[test]
    fn a_media_type_that_is_not_json_is_refused_at_its_place() -> TestResult {
        let (mut response, _) = response_and_header()?;
        let at = IrLocation::root().below(&["responses", "0"]);

        for (media, refused) in [
            (Some("application/json"), None),
            (Some("application/vnd.api+json"), None),
            (Some("text/csv"), Some("A 'text/csv' response body")),
            (None, Some("A 'missing' response body")),
        ] {
            let mut refusals = Refusals::new(TARGET);

            response.media = media.map(str::to_owned);
            refuse_unwritten_media(&response, &at, &mut refusals);

            let found = refusals.into_refusals();

            assert_eq!(found.len(), usize::from(refused.is_some()), "{media:?}");

            if let Some(description) = refused {
                assert_eq!(found[0].code, "response.media.unsupported");
                assert_eq!(found[0].member.as_deref(), Some("/responses/0/media"));
                assert!(found[0].message.starts_with(description), "{media:?}");
            }
        }

        Ok(())
    }
}
