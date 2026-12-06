//! The `vue` target as the registry holds it: its row, which sets its metadata, its options and
//! its files.

use seampact_family_front_queries::{FrontRow, FrontTarget};
use seampact_target::{ArtefactDeclaration, ArtefactId, MissingNeed, TargetId};

use crate::generate::{
    COMPOSABLES_ARTEFACT, ITEMS_OF_ARTEFACT, QUERIES_ARTEFACT, generate_vue_queries,
};
use crate::options::{VueQueryOptions, parse_vue_query_options};

/// The artefacts `composables` and `itemsOf` need.
const NEEDS_QUERIES: &[ArtefactId] = &[QUERIES_ARTEFACT];

/// The artefacts an app config can switch: the queries and composables are on by default,
/// `itemsOf` is opt-in.
const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(QUERIES_ARTEFACT),
    ArtefactDeclaration::on(COMPOSABLES_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
    ArtefactDeclaration::off(ITEMS_OF_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
];

const VUE_ROW: FrontRow<VueQueryOptions> = FrontRow {
    id: TargetId::new("vue"),
    package: "@seampact/codegen-vue",
    artefacts: ARTEFACTS,
    own_refusal_codes: &[],
    parse_options: parse_vue_query_options,
    generate: generate_vue_queries,
};

/// The `vue` target, the instance the registry holds. It reads every type through the `client`
/// link, which the fetch client provides.
pub static VUE: FrontTarget<VueQueryOptions> = FrontTarget::new(VUE_ROW);
