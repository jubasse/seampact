//! The PHP server library every PHP target shares: its options, the artefact and boot check
//! switches, the runtime classes, the PHP idioms, the generate prelude and the `PhpServer`
//! adapter. A PHP target is a row ([`PhpFrameworkRow`]) over it.

mod artefact_switches;
mod boot_check_switches;
mod doc_comments;
mod framework_route_scope;
mod generate_prelude;
mod handler_access_placement;
mod options;
mod pcre_pattern;
mod php_framework;
mod php_server;
pub mod refusal_code;
mod rules_mode;
mod runtime_classes;

pub use artefact_switches::{
    ACCESS_HOOKS_ARTEFACT, ArtefactSwitches, BOOT_CHECK_ARTEFACT, NativeAccessRelease,
    ROUTE_HELPERS_ARTEFACT,
};
pub use boot_check_switches::BootCheckSwitches;
pub use doc_comments::doc_comment_of;
pub use framework_route_scope::framework_route_scope_of;
pub use generate_prelude::{PhpPlan, php_generate_prelude, refusal_gate};
pub use handler_access_placement::HandlerAccessPlacement;
pub use options::{DEFAULT_INDENT_SPACES, PhpOptions, SHARED_OPTION_KEYS, parse_php_options};
pub use pcre_pattern::{PCRE_DELIMITERS, pcre_pattern_of, refuse_pcre_delimiter};
pub use php_framework::{
    PhpFramework, PhpFrameworkRow, PhpGenerate, PhpGenerateInput, php_server_metadata,
};
pub use php_server::PhpServer;
pub use rules_mode::RulesMode;
pub use runtime_classes::{
    API_PLATFORM_RUNTIME, LARAVEL_RUNTIME, RuntimeClasses, RuntimePackage, SHARED_RUNTIME,
    SYMFONY_RUNTIME,
};
