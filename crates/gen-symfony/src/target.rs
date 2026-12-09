//! The `symfony` target as the registry holds it: its framework row over the PHP server adapter.

use seampact_code_model::ApiLayout;
use seampact_code_model::{PhpClassFile, Statement};
use seampact_family_php::{
    HandlerAccessPlacement, NativeAccessRelease, PHP_SERVER_RELEASES, PhpFramework,
    PhpFrameworkRow, PhpGenerateInput, PhpServer, PhpTargetIdioms, SYMFONY_RUNTIME,
    no_validation_attributes,
};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{BasePathRouting, Generated, TargetFailure, TargetId};

use crate::flavour::{FlavourClaim, FlavourInput, GeneratedClass, SymfonyFlavour};
use crate::generate::generate_with_flavour;
use crate::php::InputRulesSupport;

/// How the app registers a hook, a sentence ending the hook interface's comment.
const HOOK_REGISTRATION: &str = "register one service implementing it, with autoconfiguration on";

/// The row of the Symfony framework, which a target on its placement changes in part.
pub const SYMFONY_ROW: PhpFrameworkRow = PhpFrameworkRow {
    id: TargetId::new("symfony"),
    boundary_release: None,
    native_access_release: NativeAccessRelease::Delivery(Delivery::Consumer),
    releases: PHP_SERVER_RELEASES,
    handler_access_placement: HandlerAccessPlacement::Input,
    idioms: PhpTargetIdioms {
        exception_interfaces: &[],
        native_page_classes: &[],
        hook_registration: HOOK_REGISTRATION,
        validation_attributes: no_validation_attributes,
    },
    runtime: &SYMFONY_RUNTIME,
    own_option_keys: &[],
    own_refusal_codes: &[],
    compatibility_package: "seampact/symfony",
    base_paths: BasePathRouting::Shared,
    framework_docs_off_fix: None,
    generate: generate_symfony,
};

/// The flavour of the Symfony target: the placement as it is.
static PLAIN_SYMFONY: SymfonyFlavour<()> = SymfonyFlavour {
    framework: &SYMFONY_FRAMEWORK,
    boundary_parent: "BoundarySubscriber",
    input_rules: InputRulesSupport::Accepted,
    framework_route_controllers: &[],
    claim: claim_nothing,
    files: add_no_files,
    bundle_statements: register_no_services,
};

fn generate_symfony(input: &PhpGenerateInput<'_>) -> Result<Generated, TargetFailure> {
    generate_with_flavour(&PLAIN_SYMFONY, input)
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the plain flavour fills the fallible signature of a flavour function"
)]
fn claim_nothing(
    _claim: &FlavourClaim<'_>,
    _layout: &mut ApiLayout,
    _refusals: &mut Refusals,
) -> Result<(), TargetFailure> {
    Ok(())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the plain flavour fills the fallible signature of a flavour function"
)]
fn add_no_files(_input: &FlavourInput<'_, ()>) -> Result<Vec<GeneratedClass>, TargetFailure> {
    Ok(Vec::new())
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the plain flavour fills the fallible signature of a flavour function"
)]
fn register_no_services(
    _file: &mut PhpClassFile,
    _input: &FlavourInput<'_, ()>,
) -> Result<Vec<Statement>, TargetFailure> {
    Ok(Vec::new())
}

/// The Symfony framework: its row and the metadata it sets.
pub static SYMFONY_FRAMEWORK: PhpFramework = PhpFramework::new(SYMFONY_ROW);

/// The Symfony target, the instance the registry holds.
pub static SYMFONY: PhpServer = PhpServer {
    framework: &SYMFONY_FRAMEWORK,
};
