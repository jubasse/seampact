//! The headers a response writes from its own IR headers (`ResponseHeaderEntries.php`); brief
//! NP2 ports the entries, and a response with a header answers an internal failure until then.

use seampact_ir::Response;
use seampact_target::TargetFailure;

use crate::not_ported::server_forms_not_ported;
use crate::server_forms::ResponseHeaderEntry;

/// The entries of one response, each a header the boundary writes.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a response that has IR headers, until the brief that ports
/// `ResponseHeaderEntries.php` lands; a response with none has no entry.
pub(super) fn response_header_entries_of(
    response: &Response,
) -> Result<Vec<ResponseHeaderEntry>, TargetFailure> {
    if response.headers.is_empty() {
        return Ok(Vec::new());
    }

    Err(server_forms_not_ported("response_header_entries_of"))
}
