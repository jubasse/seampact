//! The `fastify` target as the registry holds it: its framework row over the Node server adapter.

use seampact_family_node_server::{
    AcceptedNodeServerOptions, FrameworkArtefacts, FrameworkRow, NativeDocsPlacement,
    NodeFramework, NodeServer, node_server_metadata,
};
use seampact_target::{BasePathRouting, LinkKind, LinkNeed, LinkNeeds, LinkStyle, TargetId};

use crate::ajv::ajv_own_validators;
use crate::fastify_docs_module::{FASTIFY_DOCS_MODULE, fastify_docs_module_source};
use crate::fastify_module::{FASTIFY_MODULE, fastify_module_source};

/// The library of the validators the target writes itself, as the compatibility data records it.
const AJV_LIBRARY: &str = "ajv";

/// The operation types are read from a `types` link; the `validators` link may be left out, and
/// the target then writes Ajv validators itself.
const FASTIFY_CONSUMES: LinkNeeds = LinkNeeds::new(&[
    (LinkKind::Types, LinkNeed::listed(&[LinkStyle::Typescript])),
    (
        LinkKind::Validators,
        LinkNeed::from_compatibility().optional(AJV_LIBRARY),
    ),
]);

const FASTIFY_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("fastify"),
    package: "@seampact/codegen-fastify",
    artefacts: FrameworkArtefacts::WithOwnValidatorsAndNativeDocs,
    consumes: FASTIFY_CONSUMES,
    framework_docs_off_fix: Some("remove the `@fastify/swagger` registration"),
    import_specifiers: None,
    base_paths: BasePathRouting::Shared,
    own_refusal_codes: &[],
};

/// The Fastify framework: it compresses its own replies, writes Ajv validators when the entry
/// gives no `validators` link, and writes the docs for `@fastify/swagger`.
pub static FASTIFY_FRAMEWORK: NodeFramework = NodeFramework {
    native_docs: Some(NativeDocsPlacement {
        docs_module: FASTIFY_DOCS_MODULE,
        docs_source: fastify_docs_module_source,
    }),
    own_validators: Some(ajv_own_validators),
    accepted_options: AcceptedNodeServerOptions {
        compression: true,
        rules: false,
        target_keys: &[],
    },
    ..NodeFramework::thin(
        node_server_metadata(&FASTIFY_ROW),
        FASTIFY_MODULE,
        fastify_module_source,
    )
};

/// The Fastify target, the instance the registry holds.
pub static FASTIFY: NodeServer = NodeServer {
    framework: &FASTIFY_FRAMEWORK,
};
