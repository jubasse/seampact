//! The `api-platform` target as the registry holds it: the Symfony framework row with its own id,
//! package and runtime, over the Symfony placement.

use seampact_family_php::{
    API_PLATFORM_RUNTIME, INPUT_RULES_KEY, PhpFramework, PhpFrameworkRow, PhpGenerateInput,
    PhpServer,
};
use seampact_gen_symfony::{
    FlavourInput, GeneratedClass, InputRulesPolicy, SYMFONY_ROW, SymfonyFlavour,
    generate_with_flavour,
};
use seampact_target::{Generated, TargetFailure, TargetId};

use crate::convention::OWN_ROUTE_CONTROLLERS;
use crate::php::{
    ApiPlatformPlacement, bundle_services, claim_placement, processor_declarations,
    reply_decorator_declaration, resource_declarations,
};

const API_PLATFORM_ROW: PhpFrameworkRow = PhpFrameworkRow {
    id: TargetId::new("api-platform"),
    compatibility_package: "seampact/api-platform",
    runtime: &API_PLATFORM_RUNTIME,
    generate: generate_api_platform,
    own_option_keys: &[INPUT_RULES_KEY],
    ..SYMFONY_ROW
};

/// The API Platform framework: its row and the metadata it sets.
pub static API_PLATFORM_FRAMEWORK: PhpFramework = PhpFramework::new(API_PLATFORM_ROW);

/// The API Platform target, the instance the registry holds.
pub static API_PLATFORM: PhpServer = PhpServer {
    framework: &API_PLATFORM_FRAMEWORK,
};

/// The API Platform flavour of the Symfony placement: the boundary subscriber reads the operation
/// marker from the route, the app's input rules come with the transitional `inputRules` option, and
/// the api adds its resources and processors.
static API_PLATFORM_FLAVOUR: SymfonyFlavour<ApiPlatformPlacement> = SymfonyFlavour {
    framework: &API_PLATFORM_FRAMEWORK,
    boundary_parent: "ApiPlatformBoundarySubscriber",
    input_rules: InputRulesPolicy::WithOption,
    framework_route_controllers: OWN_ROUTE_CONTROLLERS,
    claim: claim_placement,
    files: api_platform_files,
    bundle_statements: bundle_services,
};

fn generate_api_platform(input: &PhpGenerateInput<'_>) -> Result<Generated, TargetFailure> {
    generate_with_flavour(&API_PLATFORM_FLAVOUR, input)
}

// The reply decorator, a resource per endpoints interface and a processor per operation.
fn api_platform_files(
    input: &FlavourInput<'_, ApiPlatformPlacement>,
) -> Result<Vec<GeneratedClass>, TargetFailure> {
    let mut files = vec![reply_decorator_declaration(input)?];

    files.extend(resource_declarations(input)?);
    files.extend(processor_declarations(input)?);

    Ok(files)
}
