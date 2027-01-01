//! The response headers of a paging style that every page of a list would fail on, or break.

use seampact_json::JsonValue;
use seampact_naming::is_http_token;
use seampact_target::IrLocation;

use super::PagingEntry;
use crate::bodies::{NamedRuntimeTemplate, RuntimeTemplate};
use crate::server_forms::{FRAMING_HEADERS, Refusals};

const HEADER_NAME_UNSUPPORTED: &str = "paging.header.name.unsupported";
const HEADER_VALUE_UNSUPPORTED: &str = "paging.header.value.unsupported";
/// The headers the reply writes for itself, beside those that frame the message.
const REPLY_HEADERS: [&str; 3] = ["content-type", "cache-control", "etag"];
/// The header of the relations, the reply's own only for a style that has `links`.
const LINK_HEADER: &str = "link";
const STYLE_HEADER_FIX: &str = "Ask the user first: correct the header in the paging style, or remove the operations that use the style from `operations`.";

/// Refuses the headers of the style `style_id`, planned as `entry`, that no page can be sent with: a name that is no
/// HTTP header name, one the reply or the HTTP server writes itself, or a fixed value with a control character.
pub fn refuse_unsendable_headers(entry: &PagingEntry, style_id: &str, refusals: &mut Refusals) {
    let response_at = IrLocation::root().below(&["pagings", style_id, "response"]);
    let has_links = !entry.links.is_empty();

    for (index, header) in entry.headers.iter().enumerate() {
        let header_at = response_at.below_index("headers", index);

        refuse_header_name(&header.name, has_links, &header_at, refusals);
        refuse_header_value(header, &header_at, refusals);
    }
}

fn refuse_header_name(name: &str, has_links: bool, at: &IrLocation, refusals: &mut Refusals) {
    let lower_name = name.to_ascii_lowercase();
    let is_owned = FRAMING_HEADERS.contains(&lower_name.as_str())
        || REPLY_HEADERS.contains(&lower_name.as_str())
        || has_links && lower_name == LINK_HEADER;
    let message = if !is_http_token(name) {
        format!("'{name}' is not an HTTP header name.")
    } else if is_owned {
        format!("The header '{name}' is written by the server, not by a paging style.")
    } else {
        return;
    };

    refusals.add(
        HEADER_NAME_UNSUPPORTED,
        message,
        STYLE_HEADER_FIX,
        &at.below(&["name"]),
    );
}

fn refuse_header_value(header: &NamedRuntimeTemplate, at: &IrLocation, refusals: &mut Refusals) {
    let RuntimeTemplate::Literal {
        value: JsonValue::String(value),
    } = &header.value
    else {
        return;
    };

    if value
        .chars()
        .any(|character| character.is_ascii_control() && character != '\t')
    {
        refusals.add(
            HEADER_VALUE_UNSUPPORTED,
            format!(
                "The value of the header '{}' holds a control character.",
                header.name
            ),
            STYLE_HEADER_FIX,
            &at.below(&["value"]),
        );
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::{PagingPosition, UrlRole};
    use seampact_target::TargetId;

    use super::*;
    use crate::bodies::AbsentRendering;
    use crate::paging::PageLink;

    fn literal(name: &str, value: &str) -> NamedRuntimeTemplate {
        NamedRuntimeTemplate {
            name: name.to_owned(),
            value: RuntimeTemplate::Literal {
                value: JsonValue::String(value.to_owned()),
            },
        }
    }

    fn entry(headers: Vec<NamedRuntimeTemplate>, links: Vec<PageLink>) -> PagingEntry {
        PagingEntry {
            position: PagingPosition::Page,
            position_param: "page".to_owned(),
            before_param: None,
            base: 1,
            limit_param: None,
            default_limit: None,
            clamped_limit: None,
            handler_result: Vec::new(),
            absent: AbsentRendering::Omit,
            body: RuntimeTemplate::Literal {
                value: JsonValue::String(String::new()),
            },
            meta: Vec::new(),
            headers,
            links,
        }
    }

    /// The code, place and message of each refusal of the headers of `entry`.
    fn refused(entry: &PagingEntry) -> Vec<(String, String, String)> {
        let mut refusals = Refusals::new(TargetId::new("test"));

        refuse_unsendable_headers(entry, "pages", &mut refusals);

        refusals
            .into_refusals()
            .into_iter()
            .map(|refusal| {
                (
                    refusal.code.as_str().to_owned(),
                    refusal.member.unwrap_or_default(),
                    refusal.message,
                )
            })
            .collect()
    }

    fn name_refusal(index: usize, message: &str) -> (String, String, String) {
        (
            HEADER_NAME_UNSUPPORTED.to_owned(),
            format!("/pagings/pages/response/headers/{index}/name"),
            message.to_owned(),
        )
    }

    #[test]
    fn a_name_that_is_no_token_and_a_value_with_a_control_character_are_refused() {
        let headers = vec![
            literal("X I:", "a"),
            literal("X-Note", "a\r\nb"),
            literal("X-Tabbed", "a\tb"),
        ];

        assert_eq!(
            refused(&entry(headers, Vec::new())),
            [
                name_refusal(0, "'X I:' is not an HTTP header name."),
                (
                    HEADER_VALUE_UNSUPPORTED.to_owned(),
                    "/pagings/pages/response/headers/1/value".to_owned(),
                    "The value of the header 'X-Note' holds a control character.".to_owned(),
                ),
            ]
        );
    }

    #[test]
    fn a_name_the_server_writes_is_refused_in_any_case() {
        let names = [
            "Content-Type",
            "content-length",
            "TRANSFER-ENCODING",
            "Connection",
            "cache-Control",
            "ETag",
        ];
        let headers = names.iter().map(|name| literal(name, "a")).collect();
        let expected: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let message =
                    format!("The header '{name}' is written by the server, not by a paging style.");

                name_refusal(index, &message)
            })
            .collect();

        assert_eq!(refused(&entry(headers, Vec::new())), expected);
    }

    #[test]
    fn a_link_header_is_refused_only_beside_the_links_of_the_style() {
        let links = vec![PageLink {
            rel: "next".to_owned(),
            role: UrlRole::Next,
        }];

        assert_eq!(refused(&entry(vec![literal("Link", "a")], Vec::new())), []);
        assert_eq!(
            refused(&entry(vec![literal("link", "a")], links)),
            [name_refusal(
                0,
                "The header 'link' is written by the server, not by a paging style."
            )]
        );
    }
}
