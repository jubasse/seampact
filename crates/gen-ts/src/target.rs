//! The `ts` target as the registry holds it: its metadata, its types descriptor and its files.

use seampact_ir::{ContractIr, IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonValue;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, Descriptor, DescriptorSet, GenerateInput, Generated, LinkKind,
    LinkOffers, LinkStyle, NoOptions, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole, parse_no_options,
};

use crate::generate::generate_types;
use crate::layout::{plan_types_layout, types_descriptor};
use crate::refusal_code;

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The artefact that switches the types on.
pub const TYPES_ARTEFACT: ArtefactId = ArtefactId::new("types");

/// The artefacts an app config can switch: the types, on by default.
const ARTEFACTS: &[ArtefactDeclaration] = &[ArtefactDeclaration::on(TYPES_ARTEFACT)];

/// The kinds the target provides: the `types` link, in the `typescript` style.
const PROVIDED: &[(LinkKind, LinkStyle)] = &[(LinkKind::Types, LinkStyle::Typescript)];

static METADATA: TargetMetadata = TargetMetadata {
    id: TargetId::new("ts"),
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
        own: Some(refusal_code::ALL),
        shared: &[
            seampact_family_typescript::refusal_code::ALL,
            seampact_plan::refusal_code::ALL,
        ],
    },
    ..TargetMetadata::BASE
};

/// The TypeScript types target.
#[derive(Debug)]
pub struct TypesTarget;

impl TargetDefinition for TypesTarget {
    type Options = NoOptions;

    fn metadata(&self) -> &TargetMetadata {
        &METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<NoOptions, TargetFailure> {
        parse_no_options(raw).map_err(TargetFailure::from)
    }

    fn generate(&self, input: &GenerateInput<'_, NoOptions>) -> Result<Generated, TargetFailure> {
        generate_types(input)
    }

    fn describe(
        &self,
        ir: &ContractIr,
        _options: &NoOptions,
    ) -> Result<DescriptorSet, TargetFailure> {
        let layout = plan_types_layout(ir)?;

        Ok(DescriptorSet {
            types: Some(Descriptor::Types(types_descriptor(ir, &layout)?)),
            ..DescriptorSet::default()
        })
    }
}
