//! The `react` target as the registry holds it: its row, which sets its metadata, its options and
//! its files.

use seampact_family_front_queries::{FrontRow, FrontTarget, QUERIES_ARTEFACT};
use seampact_target::{ArtefactDeclaration, ArtefactId, MissingNeed, TargetId};

use crate::generate::{HOOKS_ARTEFACT, ITEMS_OF_ARTEFACT, generate_react_queries};
use crate::options::{ReactQueryOptions, parse_react_query_options};
use crate::refusal_code;

const NEEDS_QUERIES: &[ArtefactId] = &[QUERIES_ARTEFACT];

/// The artefacts an app config can switch: the queries and the hooks on by default, `itemsOf`
/// off.
const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(QUERIES_ARTEFACT),
    ArtefactDeclaration::on(HOOKS_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
    ArtefactDeclaration::off(ITEMS_OF_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
];

const REACT_ROW: FrontRow<ReactQueryOptions> = FrontRow {
    id: TargetId::new("react"),
    package: "@seampact/codegen-react",
    artefacts: ARTEFACTS,
    own_refusal_codes: refusal_code::ALL,
    parse_options: parse_react_query_options,
    generate: generate_react_queries,
};

/// The `react` target, the instance the registry holds. It reads every type through the `client`
/// link, which `fetch` provides.
pub static REACT: FrontTarget<ReactQueryOptions> = FrontTarget::new(REACT_ROW);
