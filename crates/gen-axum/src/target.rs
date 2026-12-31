//! The `axum` target as the registry holds it.

use seampact_json::{JsonObject, JsonValue};
use seampact_target::{
    ACCESS_HOOKS_ARTEFACT, ArtefactDeclaration, BOOT_CHECK_ARTEFACT, FrameworkDocsOff,
    GenerateInput, Generated, RefusalCodeLists, TargetDefinition, TargetFailure, TargetId,
    TargetMetadata, TargetRole, TunableBootCheck, current_ir_support, parse_option_object,
};

use crate::generate::generate_axum;

/// The target's short id.
pub(crate) const AXUM_ID: TargetId = TargetId::new("axum");

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

const AXUM_ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::on(ACCESS_HOOKS_ARTEFACT),
];

const AXUM_BOOT_CHECKS: &[TunableBootCheck] =
    &[TunableBootCheck::FrameworkRoutes, TunableBootCheck::Hooks];

const FRAMEWORK_DOCS_OFF_FIX: &str = "this framework writes no document of its own; remove the key";

static AXUM_METADATA: TargetMetadata = TargetMetadata {
    id: AXUM_ID,
    role: TargetRole::Server,
    ir_support: current_ir_support(KINDS),
    artefacts: AXUM_ARTEFACTS,
    boot_checks: AXUM_BOOT_CHECKS,
    framework_docs_off: FrameworkDocsOff::Refused {
        fix: Some(FRAMEWORK_DOCS_OFF_FIX),
    },
    refusal_codes: RefusalCodeLists {
        own: Some(&[]),
        shared: &[
            seampact_plan::refusal_code::ALL,
            seampact_family_rust::refusal_code::ALL,
        ],
    },
    ..TargetMetadata::BASE
};

/// The `axum` target: it reads the IR alone and writes one module per api.
#[derive(Debug)]
pub struct AxumServer;

/// The instance the registry holds.
pub static AXUM: AxumServer = AxumServer;

impl TargetDefinition for AxumServer {
    type Options = JsonObject;

    fn metadata(&self) -> &TargetMetadata {
        &AXUM_METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<JsonObject, TargetFailure> {
        parse_option_object(raw).map_err(TargetFailure::from)
    }

    fn generate(&self, input: &GenerateInput<'_, JsonObject>) -> Result<Generated, TargetFailure> {
        generate_axum(input)
    }
}
