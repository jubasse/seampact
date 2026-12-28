//! The version a write sends in a request header, read before its input is validated.

use serde_json::Map;

use crate::failure::{Failure, RefusalRole};
use crate::headers::Headers;
use crate::operation::OperationContract;
use crate::request::DecodedRequest;

const IF_MATCH_HEADER: &str = "if-match";
const ANY_ENTITY_TAG: &str = "*";
const WEAK_PREFIX: &str = "W/";
const QUOTE: char = '"';
/// Around the value of a header field (RFC 9110 section 5.5).
const FIELD_WHITESPACE: [char; 2] = [' ', '\t'];

impl OperationContract {
    /// The version an `If-Match` tag carries, unquoted, for [`hand_over_version`](Self::hand_over_version).
    ///
    /// Read it before the input is validated: a write without its version is a 428 even when its input is wrong too.
    ///
    /// A weak tag counts as well: a server or a proxy that compresses a reply weakens its tag. None when the version
    /// is elsewhere: another header reaches the handler as it is.
    ///
    /// # Errors
    ///
    /// [`RefusalRole::PreconditionRequired`] when the version header is missing, empty or `*`, and
    /// [`RefusalRole::PreconditionFailed`] when an `If-Match` can match no version. The handler compares the version
    /// with the stored one.
    pub fn sent_version(&self, headers: &Headers) -> Result<Option<String>, Failure> {
        let Some(name) = self.version_header else {
            return Ok(None);
        };

        let text = headers.text(name).unwrap_or_default();
        let sent = text.trim_matches(FIELD_WHITESPACE);
        let is_if_match = name.eq_ignore_ascii_case(IF_MATCH_HEADER);

        if sent.is_empty() || (is_if_match && sent == ANY_ENTITY_TAG) {
            return Err(refused(RefusalRole::PreconditionRequired));
        }

        if !is_if_match {
            return Ok(None);
        }

        match entity_tag_value(sent) {
            Some(version) => Ok(Some(version.to_owned())),
            None => Err(refused(RefusalRole::PreconditionFailed)),
        }
    }

    /// Writes the version over the header's own text, once the input is validated and before the idempotency claim.
    ///
    /// The fingerprint of the request is then the same for `"7"` and `W/"7"`, as on every seampact server.
    ///
    /// # Errors
    ///
    /// The unexpected failure of a request contract that does not declare the version header as a text.
    pub fn hand_over_version(
        &self,
        request: &mut DecodedRequest,
        version: &str,
    ) -> Result<(), Failure> {
        let name = self.version_header.unwrap_or_default();

        if request.replace_text_header(name, version) {
            return Ok(());
        }

        Err(Failure::unexpected(format!(
            "the request contract of the operation '{}' does not declare its version header '{name}' as a text. Run \
             `seampact generate` again.",
            self.id
        )))
    }
}

/// What one entity tag holds between its quotes; none for a list or a text that is no tag.
fn entity_tag_value(sent: &str) -> Option<&str> {
    sent.strip_prefix(WEAK_PREFIX)
        .unwrap_or(sent)
        .strip_prefix(QUOTE)?
        .strip_suffix(QUOTE)
        .filter(|value| !value.contains(QUOTE))
}

fn refused(role: RefusalRole) -> Failure {
    Failure::refused(role, Map::new())
}
