//! The `adonis` target as the registry holds it: its framework row over the Node server adapter.

use seampact_family_node_server::{
    AcceptedNodeServerOptions, FrameworkArtefacts, FrameworkRow, NodeFramework, NodeServer,
    node_server_metadata,
};
use seampact_target::{BasePathRouting, LinkKind, LinkNeed, LinkNeeds, LinkStyle, TargetId};

use crate::adonis_module::{ADONIS_MODULE, adonis_module_source};
use crate::vinejs::vine_own_validators;

/// The library of the validators the target writes itself, as the compatibility data records it.
const VINE_LIBRARY: &str = "@vinejs/vine";

/// The operation types are read from a `types` link; the `validators` link may be left out, and
/// the target then writes `VineJS` validators itself.
const ADONIS_CONSUMES: LinkNeeds = LinkNeeds::new(&[
    (LinkKind::Types, LinkNeed::listed(&[LinkStyle::Typescript])),
    (
        LinkKind::Validators,
        LinkNeed::from_compatibility().optional(VINE_LIBRARY),
    ),
]);

const ADONIS_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("adonis"),
    package: "@seampact/codegen-adonis",
    artefacts: FrameworkArtefacts::WithOwnValidators,
    consumes: ADONIS_CONSUMES,
    framework_docs_off_fix: Some("this framework writes no document of its own; remove the key"),
    import_specifiers: None,
    base_paths: BasePathRouting::Shared,
    own_refusal_codes: &[],
};

/// The `AdonisJS` framework: with no `validators` link it writes `VineJS` validators itself, and
/// those take the `rules` option.
pub static ADONIS_FRAMEWORK: NodeFramework = NodeFramework {
    own_validators: Some(vine_own_validators),
    accepted_options: AcceptedNodeServerOptions {
        compression: false,
        rules: true,
        target_keys: &[],
    },
    ..NodeFramework::thin(
        node_server_metadata(&ADONIS_ROW),
        ADONIS_MODULE,
        adonis_module_source,
    )
};

/// The `AdonisJS` target, the instance the registry holds.
pub static ADONIS: NodeServer = NodeServer {
    framework: &ADONIS_FRAMEWORK,
};
