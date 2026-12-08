//! The `symfony` target as the registry holds it: its framework row over the PHP server adapter.

use seampact_family_php::{
    HandlerAccessPlacement, NativeAccessRelease, PHP_SERVER_RELEASES, PhpFramework,
    PhpFrameworkRow, PhpServer, PhpTargetIdioms, SYMFONY_RUNTIME, no_validation_attributes,
};
use seampact_plan::server_forms::Delivery;
use seampact_target::{BasePathRouting, TargetId};

use crate::generate::generate_symfony;

/// How the app registers a hook, a sentence ending the hook interface's comment.
const HOOK_REGISTRATION: &str = "register one service implementing it, with autoconfiguration on";

const SYMFONY_ROW: PhpFrameworkRow = PhpFrameworkRow {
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

/// The Symfony framework: its row and the metadata it sets.
pub static SYMFONY_FRAMEWORK: PhpFramework = PhpFramework::new(SYMFONY_ROW);

/// The Symfony target, the instance the registry holds.
pub static SYMFONY: PhpServer = PhpServer {
    framework: &SYMFONY_FRAMEWORK,
};
