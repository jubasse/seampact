//! The `echo` target as the registry holds it.

use seampact_json::{JsonObject, JsonValue};
use seampact_target::{
    ACCESS_HOOKS_ARTEFACT, ArtefactDeclaration, BOOT_CHECK_ARTEFACT, CodeLanguage,
    CompatibilityKey, FrameworkDocsOff, GenerateInput, Generated, RefusalCodeLists,
    TargetDefinition, TargetFailure, TargetId, TargetMetadata, TargetRole, TunableBootCheck,
    current_ir_support, parse_option_object,
};

use crate::api_module::ADAPTER_PACKAGE;
use crate::generate::generate_echo;

/// The target's short id.
pub(crate) const ECHO_ID: TargetId = TargetId::new("echo");

/// The declaration kinds the target reads.
const KINDS: &[&str] = &["httpOperation"];

const ECHO_ARTEFACTS: &[ArtefactDeclaration] = &[
    ArtefactDeclaration::on(BOOT_CHECK_ARTEFACT),
    ArtefactDeclaration::on(ACCESS_HOOKS_ARTEFACT),
];

const ECHO_BOOT_CHECKS: &[TunableBootCheck] =
    &[TunableBootCheck::FrameworkRoutes, TunableBootCheck::Hooks];

const FRAMEWORK_DOCS_OFF_FIX: &str = "this framework writes no document of its own; remove the key";

static ECHO_METADATA: TargetMetadata = TargetMetadata {
    id: ECHO_ID,
    role: TargetRole::Server,
    compatibility: Some(CompatibilityKey::Native {
        language: CodeLanguage::Go,
        package: ADAPTER_PACKAGE,
    }),
    ir_support: current_ir_support(KINDS),
    artefacts: ECHO_ARTEFACTS,
    boot_checks: ECHO_BOOT_CHECKS,
    framework_docs_off: FrameworkDocsOff::Refused {
        fix: Some(FRAMEWORK_DOCS_OFF_FIX),
    },
    refusal_codes: RefusalCodeLists {
        own: Some(&[]),
        shared: &[
            seampact_plan::refusal_code::ALL,
            seampact_family_go::refusal_code::ALL,
        ],
    },
    ..TargetMetadata::BASE
};

/// The `echo` target: it reads the IR alone and writes one package per api.
#[derive(Debug)]
pub struct EchoServer;

/// The instance the registry holds.
pub static ECHO: EchoServer = EchoServer;

impl TargetDefinition for EchoServer {
    type Options = JsonObject;

    fn metadata(&self) -> &TargetMetadata {
        &ECHO_METADATA
    }

    fn parse_options(&self, raw: Option<&JsonValue>) -> Result<JsonObject, TargetFailure> {
        parse_option_object(raw).map_err(TargetFailure::from)
    }

    fn generate(&self, input: &GenerateInput<'_, JsonObject>) -> Result<Generated, TargetFailure> {
        generate_echo(input)
    }
}
