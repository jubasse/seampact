//! The PHP server library every PHP target shares: its options, the artefact and boot check
//! switches, the runtime classes, the PHP idioms, the generate prelude and the `PhpServer`
//! adapter. A PHP target is a row ([`PhpFrameworkRow`]) over it.

mod artefact_switches;
mod boot_check_switches;
mod declaration_idioms;
mod framework_route_scope;
mod generate_prelude;
mod handler_access_placement;
mod input_rules_option;
mod options;
mod pcre_pattern;
mod php_framework;
mod php_releases;
mod php_server;
pub mod refusal_code;
mod runtime_classes;

pub use artefact_switches::{ArtefactSwitches, NativeAccessRelease};
pub use boot_check_switches::BootCheckSwitches;
pub use declaration_idioms::{PhpTargetIdioms, no_validation_attributes, php_declaration_idioms};
pub use framework_route_scope::framework_route_scope_of;
pub use generate_prelude::PhpPlan;
pub use handler_access_placement::HandlerAccessPlacement;
pub use input_rules_option::{INPUT_RULES_KEY, read_input_rules_option};
pub use options::PhpOptions;
pub use pcre_pattern::{pcre_pattern_of, refuse_pcre_delimiter};
pub use php_framework::{
    PhpFramework, PhpFrameworkRow, PhpGenerate, PhpGenerateInput, php_server_metadata,
};
pub use php_releases::PHP_SERVER_RELEASES;
pub use php_server::PhpServer;
pub use runtime_classes::{
    API_PLATFORM_RUNTIME, LARAVEL_RUNTIME, RuntimeClasses, RuntimePackage, SHARED_RUNTIME,
    SYMFONY_RUNTIME,
};
