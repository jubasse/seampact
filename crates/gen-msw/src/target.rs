//! The `msw` target as the registry holds it: its metadata, its options and its files.

use seampact_ir::{IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, GenerateInput, Generated, LinkKind, LinkNeed, LinkNeeds, LinkStyle,
    NoOptions, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId, TargetMetadata,
    TargetRole,
};

use crate::generate::{HANDLERS_ARTEFACT, generate_mocks};
use crate::options::parse_msw_mock_options;
use crate::refusal_code;

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefacts an app config can switch: the handlers, on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[ArtefactDeclaration::on(HANDLERS_ARTEFACT)];

/// What the target reads: the operation types, in the TypeScript style, as the fetch client does.
const CONSUMED: LinkNeeds =
    LinkNeeds::new(&[(LinkKind::Types, LinkNeed::listed(&[LinkStyle::Typescript]))]);

static METADATA: TargetMetadata = TargetMetadata {
    id: TargetId::new("msw"),
    role: TargetRole::Client,
    ir_support: IrSupport {
        ir_versions: &[IR_VERSION],
        ir_revision: IR_REVISION,
        kinds: KINDS,
        features: &[],
    },
    artefacts: ARTEFACTS,
    consumes: CONSUMED,
    refusal_codes: RefusalCodeLists {
        own: Some(refusal_code::ALL),
        shared: &[seampact_plan::refusal_code::ALL],
    },
    ..TargetMetadata::BASE
};

/// The MSW target. It reads the operation types through the `types` link, as the fetch client
/// does, and writes the answers the client reads.
#[derive(Debug)]
pub struct MswTarget;

/// The `msw` target, the instance the registry holds.
pub static MSW: MswTarget = MswTarget;

impl TargetDefinition for MswTarget {
    type Options = NoOptions;

    fn metadata(&self) -> &TargetMetadata {
        &METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<NoOptions, TargetFailure> {
        parse_msw_mock_options(raw).map_err(TargetFailure::from)
    }

    fn generate(&self, input: &GenerateInput<'_, NoOptions>) -> Result<Generated, TargetFailure> {
        generate_mocks(input)
    }
}
