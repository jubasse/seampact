//! The `nextjs` target as the registry holds it: its framework row over the Node server adapter.

use seampact_family_node_server::{
    FrameworkArtefacts, FrameworkRow, NODE_SERVER_CONSUMES, NodeFramework, NodeServer,
    node_server_metadata,
};
use seampact_target::{BasePathRouting, TargetId};

use crate::entry_refusals::next_entry_refusals;
use crate::next_module::{NEXT_IMPORT_SPECIFIERS, NEXT_MODULE, next_module_source};
use crate::refusal_code;

/// The app routes each api to its catch-all route files by base path, so two apis may not share or
/// nest one.
const NEXTJS_ROW: FrameworkRow = FrameworkRow {
    id: TargetId::new("nextjs"),
    package: "@seampact/codegen-nextjs",
    artefacts: FrameworkArtefacts::Boundary,
    consumes: NODE_SERVER_CONSUMES,
    framework_docs_off_fix: Some("this framework writes no document of its own; remove the key"),
    import_specifiers: Some(NEXT_IMPORT_SPECIFIERS),
    base_paths: BasePathRouting::Exclusive,
    own_refusal_codes: refusal_code::ALL,
};

/// The Next.js framework.
pub static NEXTJS_FRAMEWORK: NodeFramework = NodeFramework {
    entry_refusals: Some(next_entry_refusals),
    ..NodeFramework::thin(
        node_server_metadata(&NEXTJS_ROW),
        NEXT_MODULE,
        next_module_source,
    )
};

/// The Next.js target, the instance the registry holds.
pub static NEXTJS: NodeServer = NodeServer {
    framework: &NEXTJS_FRAMEWORK,
};
