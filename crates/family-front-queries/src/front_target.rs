//! The front target adapter: a registry entry is a `static` `FrontTarget` over a row of data, which
//! sets the metadata every front target shares and runs the prelude of its `generate`.

use seampact_diagnostics::InternalError;
use seampact_ir::{ContractIr, IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, ArtefactSet, ClientDescriptor, CompatibilityKey, GenerateInput, Generated,
    ImportSpecifierStyle, Link, LinkKind, LinkNeed, LinkNeeds, RefusalCodeLists, TargetDefinition,
    TargetFailure, TargetId, TargetMetadata, TargetRole, client_descriptor_of,
};

use crate::front_framework::QUERIES_ARTEFACT;
use crate::refusal_code;

/// The declaration kinds a front target reads.
const KINDS: &[&str] = &["httpOperation"];

/// What a front target reads: the client link, in the styles the compatibility data records.
const CLIENT_CONSUMED: LinkNeeds =
    LinkNeeds::new(&[(LinkKind::Client, LinkNeed::from_compatibility())]);

/// What the `generate` of a front target reads, after the prelude: the client link and its
/// descriptor, with the entry's parsed options and the files' import style.
#[derive(Debug)]
pub struct FrontInput<'run, Options> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The parsed options.
    pub options: &'run Options,
    /// The switched-on artefacts, each declared.
    pub artefacts: &'run ArtefactSet,
    /// How relative imports name their modules.
    pub import_specifiers: ImportSpecifierStyle,
    /// The client link the plan reads every type through.
    pub client_link: &'run Link,
    /// What the client link provides.
    pub client: &'run ClientDescriptor,
}

/// What sets a front target: its metadata, its option parser and its files.
#[derive(Debug)]
pub struct FrontRow<Options: 'static> {
    /// The target's short id.
    pub id: TargetId,
    /// The target's package in the compatibility data.
    pub package: &'static str,
    /// The artefacts an app config can switch, the queries artefact among them.
    pub artefacts: &'static [ArtefactDeclaration],
    /// The target's own literal refusal codes; empty when it has none.
    pub own_refusal_codes: &'static [&'static str],
    /// Parses the entry's raw options.
    pub parse_options: fn(Option<&JsonValue>) -> Result<Options, TargetFailure>,
    /// Writes the files of one api once the prelude has found the client.
    pub generate: fn(&FrontInput<'_, Options>) -> Result<Generated, TargetFailure>,
}

/// The metadata of a front target: it reads every type through the `client` link, which a fetch
/// client provides, and provides nothing.
#[must_use]
pub const fn front_target_metadata<Options>(row: &FrontRow<Options>) -> TargetMetadata {
    TargetMetadata {
        id: row.id,
        role: TargetRole::Client,
        ir_support: IrSupport {
            ir_versions: &[IR_VERSION],
            ir_revision: IR_REVISION,
            kinds: KINDS,
            features: &[],
        },
        artefacts: row.artefacts,
        consumes: CLIENT_CONSUMED,
        compatibility: Some(CompatibilityKey::Client(row.package)),
        refusal_codes: RefusalCodeLists {
            own: Some(row.own_refusal_codes),
            shared: &[refusal_code::ALL, seampact_plan::refusal_code::ALL],
        },
        ..TargetMetadata::BASE
    }
}

/// A front target: it reads every type through the `client` link and writes nothing when its
/// queries artefact is off.
#[derive(Debug)]
pub struct FrontTarget<Options: 'static> {
    metadata: TargetMetadata,
    row: FrontRow<Options>,
}

impl<Options> FrontTarget<Options> {
    /// The target `row` sets.
    #[must_use]
    pub const fn new(row: FrontRow<Options>) -> Self {
        Self {
            metadata: front_target_metadata(&row),
            row,
        }
    }
}

impl<Options> TargetDefinition for FrontTarget<Options> {
    type Options = Options;

    fn metadata(&self) -> &TargetMetadata {
        &self.metadata
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<Options, TargetFailure> {
        (self.row.parse_options)(raw)
    }

    fn generate(&self, input: &GenerateInput<'_, Options>) -> Result<Generated, TargetFailure> {
        if !input.artefacts.is_on(QUERIES_ARTEFACT) {
            return Ok(Generated::default());
        }

        let client_link = input.links.of(LinkKind::Client).ok_or_else(|| {
            InternalError::new(format!(
                "The {} target reads the client link, which the link check requires.",
                self.row.id.as_str()
            ))
        })?;
        let client = client_descriptor_of(client_link)?;

        (self.row.generate)(&FrontInput {
            ir: input.ir,
            options: &input.options,
            artefacts: input.artefacts,
            import_specifiers: input.import_specifiers,
            client_link,
            client,
        })
    }
}
