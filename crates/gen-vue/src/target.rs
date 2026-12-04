//! The `vue` target as the registry holds it: its metadata, its options and its files.

use seampact_ir::{IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, CompatibilityKey, GenerateInput, Generated, LinkKind,
    LinkNeed, LinkNeeds, MissingNeed, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole,
};

use crate::generate::{
    COMPOSABLES_ARTEFACT, ITEMS_OF_ARTEFACT, QUERIES_ARTEFACT, generate_vue_queries,
};
use crate::options::{VueQueryOptions, parse_vue_query_options};

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefacts `composables` and `itemsOf` need.
const NEEDS_QUERIES: &[ArtefactId] = &[QUERIES_ARTEFACT];

/// The artefacts an app config can switch: the queries and composables are on by default,
/// `itemsOf` is opt-in.
const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(QUERIES_ARTEFACT),
    ArtefactDeclaration::on(COMPOSABLES_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
    ArtefactDeclaration::off(ITEMS_OF_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
];

/// What the target reads: the client link, in the styles the compatibility data records.
const CONSUMED: LinkNeeds = LinkNeeds::new(&[(LinkKind::Client, LinkNeed::from_compatibility())]);

static METADATA: TargetMetadata = TargetMetadata {
    id: TargetId::new("vue"),
    role: TargetRole::Client,
    ir_support: IrSupport {
        ir_versions: &[IR_VERSION],
        ir_revision: IR_REVISION,
        kinds: KINDS,
        features: &[],
    },
    artefacts: ARTEFACTS,
    consumes: CONSUMED,
    compatibility: Some(CompatibilityKey::Client("@seampact/codegen-vue")),
    refusal_codes: RefusalCodeLists {
        own: Some(&[]),
        shared: &[
            seampact_family_front_queries::refusal_code::ALL,
            seampact_plan::refusal_code::ALL,
        ],
    },
    ..TargetMetadata::BASE
};

/// The vue target. It reads every type through the `client` link, which the fetch client
/// provides.
#[derive(Debug)]
pub struct VueTarget;

/// The `vue` target, the instance the registry holds.
pub static VUE: VueTarget = VueTarget;

impl TargetDefinition for VueTarget {
    type Options = VueQueryOptions;

    fn metadata(&self) -> &TargetMetadata {
        &METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<VueQueryOptions, TargetFailure> {
        parse_vue_query_options(raw)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, VueQueryOptions>,
    ) -> Result<Generated, TargetFailure> {
        generate_vue_queries(input)
    }
}
