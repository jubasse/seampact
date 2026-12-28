//! What sees each half of a run as it runs.

use seampact_diagnostics::{Diagnostic, InternalError};
use seampact_pipeline::{DraftIr, Half, TreeSchemaService};

/// Sees each half of a run; the oracle records them to write its expected files.
pub(crate) trait HalfWatch {
    /// The service the later halves of `api` read schemas through, `service` or a wrapper of it.
    fn watch_service(
        &mut self,
        _api: &str,
        service: Box<dyn TreeSchemaService>,
    ) -> Box<dyn TreeSchemaService> {
        service
    }

    /// `half` of `api` ran: `draft` is what it left and `diagnostics` what it reported.
    ///
    /// # Errors
    ///
    /// An [`InternalError`] when the watch cannot keep what it saw.
    fn half_ran(
        &mut self,
        _api: &str,
        _half: Half,
        _draft: &DraftIr,
        _diagnostics: &[Diagnostic],
    ) -> Result<(), InternalError> {
        Ok(())
    }
}

/// The watch of a run nobody records.
#[derive(Debug)]
pub(crate) struct Unwatched;

impl HalfWatch for Unwatched {}
