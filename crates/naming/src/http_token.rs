//! The HTTP token of RFC 9110 and RFC 6265, as the authoring `headerName` is.

/// Whether `text` is a token, which a header or cookie name has to be.
#[must_use]
pub fn is_http_token(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_http_token_character)
}

/// ASCII letters, digits and ``!#$%&'*+-.^_`|~``.
fn is_http_token_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(character)
}
