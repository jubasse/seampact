//! The `angular` target as the registry holds it: its row, which sets its metadata, its options
//! and its files.

use seampact_family_front_queries::{FrontRow, FrontTarget};
use seampact_target::{ArtefactDeclaration, ArtefactId, MissingNeed, TargetId};

use crate::generate::{QUERIES_ARTEFACT, SERVICE_ARTEFACT, generate_angular_queries};
use crate::options::{AngularQueryOptions, parse_angular_query_options};
use crate::refusal_code;

/// The artefact `service` needs.
const NEEDS_QUERIES: &[ArtefactId] = &[QUERIES_ARTEFACT];

/// The artefacts an app config can switch: the queries and the service, both on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(QUERIES_ARTEFACT),
    ArtefactDeclaration::on(SERVICE_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
];

const ANGULAR_ROW: FrontRow<AngularQueryOptions> = FrontRow {
    id: TargetId::new("angular"),
    package: "@seampact/codegen-angular",
    artefacts: ARTEFACTS,
    own_refusal_codes: refusal_code::ALL,
    parse_options: parse_angular_query_options,
    generate: generate_angular_queries,
};

/// The `angular` target, the instance the registry holds. It reads every type through the `client`
/// link, which the fetch client provides.
pub static ANGULAR: FrontTarget<AngularQueryOptions> = FrontTarget::new(ANGULAR_ROW);
