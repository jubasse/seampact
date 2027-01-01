//! The steps of the method `check`: every issue of the request in one refusal, then the version and the limit the handler
//! gets in place of those sent.

use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, Operation, ValueSourceIn};
use seampact_plan::headers::IF_MATCH_HEADER;
use seampact_plan::paging::paging_entry;
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

use crate::go_types::{GoTypes, Shape};
use crate::go_writer::GoWriter;
use crate::operation_names::{MemberNames, OperationNames};
use crate::steps_module::nameless;
use crate::value_walk::VALUE;

/// What the steps of one operation are written from.
pub(super) struct InputSteps<'run> {
    pub(super) ir: &'run ContractIr,
    pub(super) types: GoTypes<'run>,
    pub(super) operation: &'run Operation,
    pub(super) operation_names: &'run OperationNames,
    pub(super) at: IrLocation,
}

/// A parameter the handler gets another value of than the one sent.
struct ServedParam {
    /// Its field in the input.
    place: String,
    is_pointer: bool,
}

impl InputSteps<'_> {
    pub(super) fn write(
        &self,
        refusals: &mut Refusals,
        body: &mut GoWriter,
    ) -> Result<(), InternalError> {
        body.line("issues := new(seampact.Issues)");
        body.line(&format!("{VALUE}.read(x, issues)"));
        body.blank_line();

        let entity_tag = self.version(body)?;

        body.block("if issues.Any()", |refused| {
            refused.line("return x.Invalid(issues)");
        });
        body.blank_line();

        if let Some(header) = entity_tag {
            let version = if header.is_pointer {
                "new(version)"
            } else {
                "version"
            };

            body.line(&format!("{} = {version}", header.place));
            body.blank_line();
        }

        self.limit(refusals, body)
    }

    /// Writes the read of the version a write sends in a header, which refuses the request before its issues do. Gives
    /// the header the version of an entity tag replaces; the handler gets another one as it was sent.
    fn version(&self, body: &mut GoWriter) -> Result<Option<ServedParam>, InternalError> {
        let version = self
            .operation
            .concurrency
            .as_ref()
            .map(|concurrency| &concurrency.version)
            .filter(|version| version.r#in == ValueSourceIn::Header);
        let Some(name) = version.and_then(|version| version.name.as_deref()) else {
            return Ok(None);
        };

        if !name.eq_ignore_ascii_case(IF_MATCH_HEADER) {
            body.block("if _, err := x.SentVersion(); err != nil", |refused| {
                refused.line("return err");
            });
            body.blank_line();

            return Ok(None);
        }

        let param = self
            .operation
            .params
            .header
            .iter()
            .find(|param| param.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| nameless("version header", name))?;
        let header = ServedParam {
            place: served_place(
                "Headers",
                self.operation_names.headers.as_ref(),
                &param.name,
            )?,
            is_pointer: matches!(self.types.param_shape(param), Shape::Pointer),
        };

        body.line("version, err := x.SentVersion()");
        body.block("if err != nil", |refused| refused.line("return err"));
        body.blank_line();

        Ok(Some(header))
    }

    /// Writes the limit a list serves: the default of the contract for a request without one, and its largest one for
    /// a request above it, unless the check of the parameter refuses that.
    fn limit(&self, refusals: &mut Refusals, body: &mut GoWriter) -> Result<(), InternalError> {
        let mut found = Vec::new();
        let paging = paging_entry(self.ir, self.operation, &self.at, &mut found);

        refusals.add_at_free_places(found);

        let Some(paging) = paging else {
            return Ok(());
        };
        let Some(name) = paging.limit_param.as_deref() else {
            return Ok(());
        };
        let param = self
            .operation
            .params
            .query
            .iter()
            .find(|param| param.name == name)
            .ok_or_else(|| nameless("limit parameter", name))?;
        let limit = ServedParam {
            place: served_place("Query", self.operation_names.query.as_ref(), name)?,
            is_pointer: matches!(self.types.param_shape(param), Shape::Pointer),
        };
        let place = &limit.place;

        if let Some(default) = paging.default_limit.filter(|_| limit.is_pointer) {
            body.block(&format!("if {place} == nil"), |absent| {
                absent.line(&format!("{place} = new(int64({default}))"));
            });
            body.blank_line();
        }

        if let Some(clamped) = paging.clamped_limit {
            if limit.is_pointer {
                let is_sent = if paging.default_limit.is_none() {
                    format!("{place} != nil && ")
                } else {
                    String::new()
                };

                body.block(&format!("if {is_sent}*{place} > {clamped}"), |above| {
                    above.line(&format!("{place} = new(int64({clamped}))"));
                });
            } else {
                body.line(&format!("{place} = min({place}, {clamped})"));
            }

            body.blank_line();
        }

        Ok(())
    }
}

/// The field of the parameter `name` in the part `part` of the input.
fn served_place(
    part: &str,
    names: Option<&MemberNames>,
    name: &str,
) -> Result<String, InternalError> {
    let field = names
        .and_then(|names| names.fields.get(name))
        .ok_or_else(|| nameless("parameter", name))?;

    Ok(format!("{VALUE}.{part}.{field}"))
}
