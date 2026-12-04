//! The `react` target as the registry holds it: its metadata, its options and its files.

use seampact_ir::{IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, CompatibilityKey, GenerateInput, Generated, LinkKind,
    LinkNeed, LinkNeeds, MissingNeed, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole,
};

use crate::generate::{HOOKS_ARTEFACT, ITEMS_OF_ARTEFACT, generate_react_queries};
use crate::options::{ReactQueryOptions, parse_react_query_options};
use crate::refusal_code;
use seampact_family_front_queries::{QUERIES_ARTEFACT, refusal_code as front_refusal_code};

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefacts an app config can switch: the queries and the hooks on by default, `itemsOf`
/// off.
const ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(QUERIES_ARTEFACT),
    ArtefactDeclaration::on(HOOKS_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
    ArtefactDeclaration::off(ITEMS_OF_ARTEFACT).needing(NEEDS_QUERIES, MissingNeed::Refuse),
];

const NEEDS_QUERIES: &[ArtefactId] = &[QUERIES_ARTEFACT];

/// What the target reads: the client, in the styles the compatibility data records for it.
const CONSUMED: LinkNeeds = LinkNeeds::new(&[(LinkKind::Client, LinkNeed::from_compatibility())]);

static METADATA: TargetMetadata = TargetMetadata {
    id: TargetId::new("react"),
    role: TargetRole::Client,
    ir_support: IrSupport {
        ir_versions: &[IR_VERSION],
        ir_revision: IR_REVISION,
        kinds: KINDS,
        features: &[],
    },
    artefacts: ARTEFACTS,
    consumes: CONSUMED,
    compatibility: Some(CompatibilityKey::Client("@seampact/codegen-react")),
    refusal_codes: RefusalCodeLists {
        own: Some(refusal_code::ALL),
        shared: &[seampact_plan::refusal_code::ALL, front_refusal_code::ALL],
    },
    ..TargetMetadata::BASE
};

/// The react target. It reads every type through the `client` link, which `fetch` provides.
#[derive(Debug)]
pub struct ReactTarget;

/// The `react` target, the instance the registry holds.
pub static REACT: ReactTarget = ReactTarget;

impl TargetDefinition for ReactTarget {
    type Options = ReactQueryOptions;

    fn metadata(&self) -> &TargetMetadata {
        &METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<ReactQueryOptions, TargetFailure> {
        parse_react_query_options(raw)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, ReactQueryOptions>,
    ) -> Result<Generated, TargetFailure> {
        generate_react_queries(input)
    }
}
