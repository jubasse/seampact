//! The header an operation reads the version of what it writes from.

use seampact_ir::{Operation, ValueSourceIn};
use seampact_target::IrLocation;

use super::{ContractTables, HeaderContract};
use crate::go_literal::string_literal;
use crate::go_value::keyed_value;

/// The header whose version stands between quotes, as an entity tag.
const IF_MATCH_HEADER: &str = "if-match";

impl ContractTables<'_, '_> {
    /// The version header of `operation`; none for a version read elsewhere, or for an operation without one.
    pub(super) fn version_header(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Option<HeaderContract> {
        let version = &operation.concurrency.as_ref()?.version;

        if version.r#in != ValueSourceIn::Header {
            return None;
        }

        let Some(name) = &version.name else {
            self.refusals.inconsistent(
                "ir.concurrency.version.name",
                "A header version without its header name",
                &at.below(&["concurrency", "version"]),
            );

            return None;
        };
        let header = name.to_ascii_lowercase();
        let mut entries = vec![("Name".to_owned(), string_literal(&header))];

        if header == IF_MATCH_HEADER {
            entries.push(("IsEntityTag".to_owned(), "true".to_owned()));
        }

        Some(HeaderContract {
            value: keyed_value("&seampact.VersionHeader", &entries),
            header,
        })
    }
}
