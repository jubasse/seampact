//! The `angular` target as the registry holds it: its metadata, its options and its files.

use seampact_ir::{IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, CompatibilityKey, GenerateInput, Generated, LinkKind,
    LinkNeed, LinkNeeds, MissingNeed, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole,
};

use crate::generate::{QUERIES_ARTEFACT, SERVICE_ARTEFACT, generate_angular_queries};
use crate::options::{AngularQueryOptions, parse_angular_query_options};
use crate::refusal_code;

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefact `service` needs.
const NEEDS_QUERIES: &[ArtefactId] = &[QUERIES_ARTEFACT];

/// The artefacts an app config can switch: the queries and the service, both on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(QUERIES_ARTEFACT),
    ArtefactDeclaration::on(SERVICE_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
];

/// What the target reads: the client link, in the styles the compatibility data records.
const CONSUMED: LinkNeeds = LinkNeeds::new(&[(LinkKind::Client, LinkNeed::from_compatibility())]);

static METADATA: TargetMetadata = TargetMetadata {
    id: TargetId::new("angular"),
    role: TargetRole::Client,
    ir_support: IrSupport {
        ir_versions: &[IR_VERSION],
        ir_revision: IR_REVISION,
        kinds: KINDS,
        features: &[],
    },
    artefacts: ARTEFACTS,
    consumes: CONSUMED,
    compatibility: Some(CompatibilityKey::Client("@seampact/codegen-angular")),
    refusal_codes: RefusalCodeLists {
        own: Some(refusal_code::ALL),
        shared: &[
            seampact_family_front_queries::refusal_code::ALL,
            seampact_plan::refusal_code::ALL,
        ],
    },
    ..TargetMetadata::BASE
};

/// The angular target. It reads every type through the `client` link, which the fetch client
/// provides.
#[derive(Debug)]
pub struct AngularTarget;

/// The `angular` target, the instance the registry holds.
pub static ANGULAR: AngularTarget = AngularTarget;

impl TargetDefinition for AngularTarget {
    type Options = AngularQueryOptions;

    fn metadata(&self) -> &TargetMetadata {
        &METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<AngularQueryOptions, TargetFailure> {
        parse_angular_query_options(raw)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, AngularQueryOptions>,
    ) -> Result<Generated, TargetFailure> {
        generate_angular_queries(input)
    }
}
