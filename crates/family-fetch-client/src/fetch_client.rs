//! The fetch client adapter: a registry entry is a `static` instance of it over the files its
//! target writes.

use seampact_ir::{ContractIr, IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, DescriptorSet, GenerateInput, Generated, LinkKind, LinkNeed, LinkNeeds,
    LinkOffers, LinkStyle, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole,
};

use crate::describe::describe_client;
use crate::generate::CLIENT_ARTEFACT;
use crate::options::{FetchClientOptions, parse_fetch_client_options};

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefacts an app config can switch: the client, on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[ArtefactDeclaration::on(CLIENT_ARTEFACT)];

/// What a client target reads: the operation types, in the TypeScript style.
const CONSUMED: LinkNeeds =
    LinkNeeds::new(&[(LinkKind::Types, LinkNeed::listed(&[LinkStyle::Typescript]))]);

/// What it provides: the `client` link, in the `fetch` style.
const PROVIDED: &[(LinkKind, LinkStyle)] = &[(LinkKind::Client, LinkStyle::Fetch)];

/// What the target writes for one api.
pub type GenerateClientFiles =
    fn(&GenerateInput<'_, FetchClientOptions>) -> Result<Generated, TargetFailure>;

/// The metadata of the client target `id`: it reads the operation types through the `types` link
/// and provides the `client` link the front targets consume.
#[must_use]
pub const fn fetch_client_metadata(id: TargetId) -> TargetMetadata {
    TargetMetadata {
        id,
        role: TargetRole::Client,
        ir_support: IrSupport {
            ir_versions: &[IR_VERSION],
            ir_revision: IR_REVISION,
            kinds: KINDS,
            features: &[],
        },
        artefacts: ARTEFACTS,
        consumes: CONSUMED,
        provides: LinkOffers::new(PROVIDED),
        refusal_codes: RefusalCodeLists {
            own: Some(&[]),
            shared: &[
                seampact_family_typescript::refusal_code::ALL,
                crate::refusal_code::ALL,
                seampact_plan::refusal_code::ALL,
            ],
        },
        ..TargetMetadata::BASE
    }
}

/// A fetch client target: its metadata and the files it writes. It reads the operation types
/// through the `types` link and provides the `client` link.
#[derive(Debug)]
pub struct FetchClient {
    /// The target's metadata.
    pub metadata: TargetMetadata,
    /// The files the target writes for one api.
    pub generate: GenerateClientFiles,
}

impl TargetDefinition for FetchClient {
    type Options = FetchClientOptions;

    fn metadata(&self) -> &TargetMetadata {
        &self.metadata
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<FetchClientOptions, TargetFailure> {
        parse_fetch_client_options(raw).map_err(TargetFailure::from)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, FetchClientOptions>,
    ) -> Result<Generated, TargetFailure> {
        (self.generate)(input)
    }

    fn describe(
        &self,
        ir: &ContractIr,
        options: &FetchClientOptions,
    ) -> Result<DescriptorSet, TargetFailure> {
        describe_client(ir, *options)
    }
}
