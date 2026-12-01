//! The `class-validator` target as the registry holds it: its metadata, its validators descriptor and its files.

use seampact_family_validators::{
    ValidatorsOptions, parse_validators_options, plan_validators_layout, validators_descriptor,
};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, Descriptor, DescriptorSet, GenerateInput, Generated, LinkKind,
    LinkOffers, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId, TargetMetadata,
    TargetRole,
};

use crate::generate::generate_validators;
use crate::layout::CLASS_VALIDATOR_STYLE;
use seampact_ir::{ContractIr, IR_REVISION, IR_VERSION, IrSupport};

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefact that switches the validators on.
pub const VALIDATORS_ARTEFACT: ArtefactId = ArtefactId::new("validators");

/// The artefacts an app config can switch: the validators, on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[ArtefactDeclaration::on(VALIDATORS_ARTEFACT)];

/// The kinds the target provides: the `validators` link, in the `class-validator` style.
const PROVIDED: &[(LinkKind, seampact_target::LinkStyle)] =
    &[(LinkKind::Validators, CLASS_VALIDATOR_STYLE)];

static METADATA: TargetMetadata = TargetMetadata {
    id: TargetId::new("class-validator"),
    role: TargetRole::Provider,
    ir_support: IrSupport {
        ir_versions: &[IR_VERSION],
        ir_revision: IR_REVISION,
        kinds: KINDS,
        features: &[],
    },
    artefacts: ARTEFACTS,
    provides: LinkOffers::new(PROVIDED),
    refusal_codes: RefusalCodeLists {
        own: Some(&[]),
        shared: &[
            seampact_family_validators::refusal_code::ALL,
            seampact_plan::refusal_code::ALL,
        ],
    },
    ..TargetMetadata::BASE
};

/// The class-validator validators target.
#[derive(Debug)]
pub struct ClassValidatorTarget;

impl TargetDefinition for ClassValidatorTarget {
    type Options = ValidatorsOptions;

    fn metadata(&self) -> &TargetMetadata {
        &METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<ValidatorsOptions, TargetFailure> {
        parse_validators_options(raw).map_err(TargetFailure::from)
    }

    fn generate(
        &self,
        input: &GenerateInput<'_, ValidatorsOptions>,
    ) -> Result<Generated, TargetFailure> {
        generate_validators(input)
    }

    fn describe(
        &self,
        ir: &ContractIr,
        _options: &ValidatorsOptions,
    ) -> Result<DescriptorSet, TargetFailure> {
        let layout = plan_validators_layout(ir)?;

        Ok(DescriptorSet {
            validators: Some(Descriptor::Validators(validators_descriptor(
                ir,
                &layout,
                CLASS_VALIDATOR_STYLE,
            )?)),
            ..DescriptorSet::default()
        })
    }
}
