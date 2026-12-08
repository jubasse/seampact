//! The services API Platform's bundle registers and the tags it reads (`ApiPlatformFlavour.php`).

/// The namespace segment the API Platform classes sit under, beside the Symfony placement's.
pub(crate) const PLACEMENT_NAMESPACE_SEGMENT: &str = "ApiPlatform";

/// The tag API Platform finds a state processor by.
pub(crate) const PROCESSOR_TAG: &str = "api_platform.state_processor";

/// The service id of API Platform's main state processor, which the reply decorator decorates.
pub(crate) const MAIN_PROCESSOR: &str = "api_platform.state_processor.main";

/// Between API Platform's write step (100) and its serialize step (200), where its object-mapper
/// processor sits at 150.
pub(crate) const REPLY_DECORATION_PRIORITY: i64 = 150;

/// The controllers of API Platform's own routes (documentation, entrypoint, errors, context),
/// which are framework routes.
pub(crate) const OWN_ROUTE_CONTROLLERS: &[&str] = &[
    "api_platform.action.documentation",
    "api_platform.action.entrypoint",
    "api_platform.action.not_exposed",
    "api_platform.jsonld.action.context",
];

/// The start of every hook tag, `TAG_PREFIX` of the Symfony runtime's `Hooks`.
pub(crate) const HOOK_TAG_PREFIX: &str = "seampact.";

/// The end of the tag of the app's input rules, `INPUT_RULES_TAG_SUFFIX` of the runtime.
pub(crate) const INPUT_RULES_TAG_SUFFIX: &str = ".input_rules";
