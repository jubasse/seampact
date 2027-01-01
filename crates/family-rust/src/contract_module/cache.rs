//! The table of the cache of an operation's successes: their `Cache-Control`, `Vary` and kind of `ETag`.

use seampact_code_model::rights_of_response;
use seampact_ir::derivation_ids::CONCURRENCY_VERSION;
use seampact_ir::{CallerKind, Operation, Response};
use seampact_plan::is_answered_by_boundary;
use seampact_target::IrLocation;

use super::templates::text_value;
use super::{Addition, ContractModule, Table};
use crate::rust_expression::Expression;

/// The runtime names of a cache table, imported only by an api that has one.
pub(super) const CACHE_IMPORT: &str = "use ::seampact_runtime::{CacheContract, ReplyTag};";

const NO_STORE: &str = "no-store";

/// Where the `ETag` of an operation's successes comes from, the one that answers fewer 304 last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum TagKind {
    Body,
    Version,
    VersionWithoutNotModified,
}

impl ContractModule<'_> {
    /// Writes the table of the cache of `operation`, none when it has no cache.
    pub(super) fn cache(&mut self, operation: &Operation, prefix: &str, at: &IrLocation) {
        let Some(cache) = &operation.cache else {
            return;
        };
        let tag = if cache.etag {
            match tag_kind(operation) {
                TagKind::Body => "ReplyTag::Body",
                TagKind::Version => "ReplyTag::Version",
                TagKind::VersionWithoutNotModified => "ReplyTag::VersionWithoutNotModified",
            }
        } else {
            "ReplyTag::Untagged"
        };
        let mut additions = Vec::new();

        if cache.no_store {
            for method in ["for_anonymous", "for_identified"] {
                additions.push(Addition {
                    method,
                    argument: text_value(NO_STORE),
                });
            }
        } else {
            for (index, entry) in cache.per_caller_kind.iter().enumerate() {
                let method = match &entry.caller {
                    CallerKind::Anonymous => "for_anonymous",
                    CallerKind::Identified => "for_identified",
                    CallerKind::Unknown(unknown) => {
                        let caller_at = at
                            .below(&["cache"])
                            .below_index("perCallerKind", index)
                            .below(&["caller"]);

                        self.refusals.unknown_value(&caller_at, unknown.as_str());

                        continue;
                    }
                };

                additions.push(Addition {
                    method,
                    argument: text_value(&entry.cache_control),
                });
            }
        }

        if !cache.vary.is_empty() {
            additions.push(Addition {
                method: "varying_on",
                argument: text_value(&cache.vary.join(", ")),
            });
        }

        self.table(&Table {
            name: format!("{prefix}_CACHE"),
            type_name: "CacheContract",
            variable: "cache",
            value: Expression::call("CacheContract::new", vec![Expression::text(tag)]),
            additions,
        });
    }
}

/// The kind of tag of every success of `operation`.
///
/// Successes that differ share the one that answers fewer 304: the runtime tags a reply without a version by its body,
/// whichever of the three it is.
fn tag_kind(operation: &Operation) -> TagKind {
    operation
        .responses
        .iter()
        .filter(|response| response.body.is_some() && !is_answered_by_boundary(response))
        .filter(|response| has_version_tag(response))
        .map(|response| {
            if rights_of_response(operation, response).next().is_some() {
                TagKind::VersionWithoutNotModified
            } else {
                TagKind::Version
            }
        })
        .max()
        .unwrap_or(TagKind::Body)
}

/// Whether the boundary writes the `ETag` of `response` from the version of its item.
fn has_version_tag(response: &Response) -> bool {
    response.headers.iter().any(|header| {
        header
            .derived_from
            .as_ref()
            .is_some_and(|derived| derived.derivation == CONCURRENCY_VERSION)
    })
}
