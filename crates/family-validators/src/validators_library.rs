//! The row of a validators library and the adapter that makes it a target.

use seampact_ir::{ContractIr, IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_plan::validators::ValidatorsLayout;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, Descriptor, DescriptorSet, GenerateInput, Generated, LinkKind,
    LinkOffers, LinkStyle, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole,
};

use crate::layout::validators_descriptor;
use crate::rules_option::{ValidatorsOptions, parse_validators_options};
use crate::shared_generation::{ValidatorsRendering, generate_shared_validators};

/// The declaration kinds a validators target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefact that switches the validators on.
pub const VALIDATORS_ARTEFACT: ArtefactId = ArtefactId::new("validators");

/// The artefacts an app config can switch: the validators, on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[ArtefactDeclaration::on(VALIDATORS_ARTEFACT)];

/// How a library writes its files: the shared skeleton over its renderers, or a skeleton of its
/// own.
#[derive(Debug, Clone, Copy)]
pub enum ValidatorsGeneration {
    /// The shared skeleton of schema modules, operation input module, checks, support and index.
    Shared(ValidatorsRendering),
    /// A library whose files do not follow that skeleton writes them itself.
    Own(fn(&GenerateInput<'_, ValidatorsOptions>) -> Result<Generated, TargetFailure>),
}

/// What a validators library sets, as data.
#[derive(Debug, Clone, Copy)]
pub struct ValidatorsLibrary {
    /// The target's short id.
    pub id: &'static str,
    /// The style of the `validators` link the target provides.
    pub style: LinkStyle,
    /// The links the target provides: the `validators` link in `style`.
    pub provided: &'static [(LinkKind, LinkStyle)],
    /// Plans the export names of the api; a library that limits wire names plans them within it.
    pub plan_layout: fn(&ContractIr) -> Result<ValidatorsLayout, TargetFailure>,
    /// How the library writes the files of one api when the artefact is on.
    pub generation: ValidatorsGeneration,
}

/// The metadata of a validators target: it reads the declaration kinds of an HTTP api and
/// provides the `validators` link.
#[must_use]
pub const fn validators_metadata(row: &ValidatorsLibrary) -> TargetMetadata {
    TargetMetadata {
        id: TargetId::new(row.id),
        role: TargetRole::Provider,
        ir_support: IrSupport {
            ir_versions: &[IR_VERSION],
            ir_revision: IR_REVISION,
            kinds: KINDS,
            features: &[],
        },
        artefacts: ARTEFACTS,
        provides: LinkOffers::new(row.provided),
        refusal_codes: RefusalCodeLists {
            own: Some(&[]),
            shared: &[crate::refusal_code::ALL, seampact_plan::refusal_code::ALL],
        },
        ..TargetMetadata::BASE
    }
}

/// A validators target: a registry entry is a `static` instance of it over a library's row.
#[derive(Debug)]
pub struct ValidatorsTarget {
    library: ValidatorsLibrary,
    metadata: TargetMetadata,
}

impl ValidatorsTarget {
    /// The target of the library `library`.
    #[must_use]
    pub const fn new(library: ValidatorsLibrary) -> Self {
        Self {
            metadata: validators_metadata(&library),
            library,
        }
    }
}

impl TargetDefinition for ValidatorsTarget {
    type Options = ValidatorsOptions;

    fn metadata(&self) -> &TargetMetadata {
        &self.metadata
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<ValidatorsOptions, TargetFailure> {
        parse_validators_options(raw).map_err(TargetFailure::from)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, ValidatorsOptions>,
    ) -> Result<Generated, TargetFailure> {
        match &self.library.generation {
            ValidatorsGeneration::Shared(rendering) => generate_shared_validators(input, rendering),
            ValidatorsGeneration::Own(generate) => generate(input),
        }
    }

    fn describe(
        &self,
        ir: &ContractIr,
        _options: &ValidatorsOptions,
    ) -> Result<DescriptorSet, TargetFailure> {
        let layout = (self.library.plan_layout)(ir)?;

        Ok(DescriptorSet {
            validators: Some(Descriptor::Validators(validators_descriptor(
                ir,
                &layout,
                self.library.style,
            )?)),
            ..DescriptorSet::default()
        })
    }
}
