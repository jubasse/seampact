//! What a hook denies with: an enum of the codes its declaration lists.

use seampact_ir::RetryHeader;
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use super::{Hook, HooksModule};
use crate::operations_module::errors::{
    DeclaredErrors, ERROR_DERIVE, error_conversion, error_variants,
};
use crate::rust_writer::RustWriter;

/// The constants of the errors, as a module beside `operations` names them.
const CONSTANT_PATH: &str = "operations::";

impl HooksModule<'_> {
    /// Writes the enum of the denials of `hook`, and what the boundary makes of it.
    pub(super) fn denial(&mut self, writer: &mut RustWriter, hook: &Hook<'_>) {
        let declared = DeclaredErrors {
            ir: self.ir,
            types: self.types,
            constants: &self.names.error_constants,
            variants: &hook.names.denial_variants,
            constant_path: CONSTANT_PATH,
        };
        let errors_at = hook.at.below(&["errors"]);
        let mut errors = Vec::with_capacity(hook.names.denial_variants.len());

        for code in hook.names.denial_variants.keys() {
            let delay = self.common_delay(code, hook, &errors_at);

            errors.extend(declared.error(code, delay, &errors_at, self.refusals));
        }

        let denial = &hook.names.denial;

        writer.blank_line();
        writer.line(&format!("/// Why {} is refused.", hook.subject));
        writer.line(ERROR_DERIVE);
        writer.block(&format!("pub enum {denial}"), |body| {
            error_variants(body, &errors);
        });
        error_conversion(writer, denial, &errors, None);
        failure_conversion(writer, denial);
    }

    /// The header that repeats the delay of `code`, with where it is declared: the same on each operation that calls
    /// the hook, since the enum does not know which one asks.
    fn common_delay<'hook>(
        &mut self,
        code: &str,
        hook: &Hook<'hook>,
        at: &IrLocation,
    ) -> Option<(&'hook RetryHeader, IrLocation)> {
        let mut headers = hook
            .operations
            .iter()
            .flat_map(|operation| &operation.errors)
            .filter(|error| error.code.as_str() == code)
            .map(|error| error.retry_header.as_ref());
        let first = headers.next()?;

        if headers.any(|header| !is_same_header(first, header)) {
            self.refusals.waiting(
                "denial.retryHeader",
                &format!(
                    "The denial '{code}', whose delay header differs between the operations that ask {},",
                    hook.subject.replace('`', "'")
                ),
                at,
                Delivery::Consumer,
            );
        }

        first.map(|header| (header, at.below(&[code, "retryHeader", "unit"])))
    }
}

fn is_same_header(left: Option<&RetryHeader>, right: Option<&RetryHeader>) -> bool {
    let written = |header: &RetryHeader| {
        (
            header.name.clone(),
            header.param.clone(),
            header.unit.clone(),
        )
    };

    left.map(written) == right.map(written)
}

fn failure_conversion(writer: &mut RustWriter, denial: &str) {
    writer.blank_line();
    writer.block(&format!("impl From<{denial}> for Failure"), |body| {
        let signature = format!("fn from(denial: {denial}) -> Self");
        let convert = |method: &mut RustWriter| method.line("denial.into_failure()");

        if body.fits(&format!("{signature} {{")) {
            body.block(&signature, convert);

            return;
        }

        body.line("fn from(");
        body.indented(|parameters| parameters.line(&format!("denial: {denial},")));
        body.block(") -> Self", convert);
    });
}
