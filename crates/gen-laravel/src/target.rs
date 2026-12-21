//! The `laravel` target as the registry holds it: its framework row over the PHP server adapter.

use seampact_code_model::PHP_LARAVEL;
use seampact_family_php::{
    HandlerAccessPlacement, LARAVEL_RUNTIME, NativeAccessRelease, PHP_SERVER_RELEASES,
    PhpFramework, PhpFrameworkRow, PhpServer, PhpTargetIdioms, no_validation_attributes,
    php_server_metadata,
};
use seampact_ir::{ContractIr, IrSupport, Layer, Origin, RELATIONSHIPS_FEATURE};
use seampact_plan::server_forms::Delivery;
use seampact_target::{BasePathRouting, TargetId, TargetMetadata};

use crate::convention::{OPTIONS_ROUTES_INVALID, ROUTES_KEY};
use crate::generate::generate_laravel;

/// The interface Laravel's exception handler reads to leave a declared error unreported.
const SHOULDNT_REPORT: &str = "Illuminate\\Contracts\\Debug\\ShouldntReport";

/// The pack whose layer holds the paging styles Laravel answers with its paginators.
const LARAVEL_PACK_NAME: &str = "@seampact/pack-laravel";

/// The pack whose records the boundary writes as JSON:API resource objects.
pub(crate) const JSONAPI_PACK_NAME: &str = "@seampact/pack-jsonapi";

/// Whether `origin` is the layer of the pack named `pack_name`.
pub(crate) fn is_from_pack(origin: &Origin, pack_name: &str) -> bool {
    matches!(&origin.layer, Layer::Pack(name) if name.as_str() == pack_name)
}

const PAGES_PAGINATOR: (&str, &str) = (
    "laravelPages",
    "Illuminate\\Contracts\\Pagination\\LengthAwarePaginator",
);

const CURSOR_PAGINATOR: (&str, &str) = (
    "laravelCursor",
    "Illuminate\\Contracts\\Pagination\\CursorPaginator",
);

/// The paging styles of `@seampact/pack-laravel` whose handler answers Laravel's paginator.
const PACK_PAGINATORS: &[(&str, &str)] = &[PAGES_PAGINATOR, CURSOR_PAGINATOR];

/// The paginators of the pack's styles that `ir` holds from the pack's own layer: a style of the
/// same id an api declares itself keeps its generated page.
pub(crate) fn pack_paginators_of(ir: &ContractIr) -> &'static [(&'static str, &'static str)] {
    let from_pack = |(style, _): &(&str, &str)| {
        ir.pagings
            .get(*style)
            .is_some_and(|paging| is_from_pack(&paging.origin, LARAVEL_PACK_NAME))
    };

    match (from_pack(&PAGES_PAGINATOR), from_pack(&CURSOR_PAGINATOR)) {
        (true, true) => PACK_PAGINATORS,
        (true, false) => &[PAGES_PAGINATOR],
        (false, true) => &[CURSOR_PAGINATOR],
        (false, false) => &[],
    }
}

const LARAVEL_ROW: PhpFrameworkRow = PhpFrameworkRow {
    id: TargetId::new("laravel"),
    boundary_release: None,
    native_access_release: NativeAccessRelease::Delivery(Delivery::Consumer),
    releases: PHP_SERVER_RELEASES,
    handler_access_placement: HandlerAccessPlacement::Request,
    idioms: PhpTargetIdioms {
        exception_interfaces: &[SHOULDNT_REPORT],
        native_page_classes: PACK_PAGINATORS,
        hook_registration: "bind it in the container",
        validation_attributes: no_validation_attributes,
    },
    runtime: &LARAVEL_RUNTIME,
    own_option_keys: &[ROUTES_KEY],
    own_refusal_codes: &[OPTIONS_ROUTES_INVALID],
    compatibility_package: "seampact/laravel",
    base_paths: BasePathRouting::Shared,
    framework_docs_off_fix: None,
    generate: generate_laravel,
};

/// The Laravel framework: its row and the metadata it sets, its files laid out as Laravel Pint
/// leaves them.
pub static LARAVEL_FRAMEWORK: PhpFramework = PhpFramework {
    metadata: TargetMetadata {
        code_style: PHP_LARAVEL.style,
        ir_support: IrSupport {
            features: &[RELATIONSHIPS_FEATURE],
            ..php_server_metadata(&LARAVEL_ROW).ir_support
        },
        ..php_server_metadata(&LARAVEL_ROW)
    },
    row: LARAVEL_ROW,
};

/// The Laravel target, the instance the registry holds.
pub static LARAVEL: PhpServer = PhpServer {
    framework: &LARAVEL_FRAMEWORK,
};
