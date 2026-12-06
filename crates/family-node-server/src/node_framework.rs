//! A Node server framework as its family library holds it: the row of data that sets its
//! metadata, and the placement that adds its files to the shared boundary.

use seampact_family_validators::ValidatorsOptions;
use seampact_ir::{ContractIr, IR_REVISION, IR_VERSION, IrSupport};
use seampact_json::JsonObject;
use seampact_target::{
    ArtefactDeclaration, ArtefactId, BasePathRouting, CompatibilityKey, FrameworkRouteCheck,
    ImportSpecifierStyle, LinkKind, LinkNeed, LinkNeeds, LinkStyle, MissingNeed,
    NATIVE_DOCS_ARTEFACT, Refusal, RefusalCodeLists, TargetFailure, TargetId, TargetMetadata,
    TargetRole, TunableBootCheck,
};

use crate::boundary_files::{
    BOUNDARY_ARTEFACT, INDEX_ARTEFACT, OWN_VALIDATORS_ARTEFACT, OwnValidators,
};
use crate::handlers_source::HandlerParameters;
use crate::native_docs_reader::NativeDocsContract;
use crate::options::{AcceptedNodeServerOptions, NodeServerOptions};
use crate::server_runtime_check::SERVER_RUNTIME_PACKAGE;

/// The declaration kinds a Node server target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The boot checks a Node server target generates that its app config entry may tune.
const NODE_SERVER_BOOT_CHECKS: &[TunableBootCheck] =
    &[TunableBootCheck::FrameworkRoutes, TunableBootCheck::Hooks];

/// What a framework that reads a `validators` link consumes: TypeScript types, and the validator
/// styles the compatibility data records for it.
pub const NODE_SERVER_CONSUMES: LinkNeeds = LinkNeeds::new(&[
    (LinkKind::Types, LinkNeed::listed(&[LinkStyle::Typescript])),
    (LinkKind::Validators, LinkNeed::from_compatibility()),
]);

/// What a framework consumes when its `validators` link may be left out: as
/// [`NODE_SERVER_CONSUMES`], but without a link the target writes its own validators with the
/// library `$own_library`, a `&'static str` constant as the compatibility data records it. A macro
/// because the slice of needs must be a constant.
#[macro_export]
macro_rules! node_server_consumes_with_own_validators {
    ($own_library:expr) => {
        ::seampact_target::LinkNeeds::new(&[
            (
                ::seampact_target::LinkKind::Types,
                ::seampact_target::LinkNeed::listed(&[::seampact_target::LinkStyle::Typescript]),
            ),
            (
                ::seampact_target::LinkKind::Validators,
                ::seampact_target::LinkNeed::from_compatibility().optional($own_library),
            ),
        ])
    };
}

const NEEDS_BOUNDARY: &[ArtefactId] = &[BOUNDARY_ARTEFACT];

const BOUNDARY: ArtefactDeclaration = ArtefactDeclaration::on(BOUNDARY_ARTEFACT);
const INDEX: ArtefactDeclaration =
    ArtefactDeclaration::on(INDEX_ARTEFACT).needing(NEEDS_BOUNDARY, MissingNeed::LeaveOff);
const OWN_VALIDATORS: ArtefactDeclaration = ArtefactDeclaration::on(OWN_VALIDATORS_ARTEFACT);
const NATIVE_DOCS: ArtefactDeclaration =
    ArtefactDeclaration::off(NATIVE_DOCS_ARTEFACT).needing(NEEDS_BOUNDARY, MissingNeed::Refuse);

const BOUNDARY_ARTEFACTS: &[ArtefactDeclaration] = &[BOUNDARY, INDEX];
const BOUNDARY_WITH_OWN_VALIDATORS: &[ArtefactDeclaration] = &[BOUNDARY, INDEX, OWN_VALIDATORS];
const BOUNDARY_WITH_NATIVE_DOCS: &[ArtefactDeclaration] = &[BOUNDARY, INDEX, NATIVE_DOCS];
const BOUNDARY_WITH_BOTH: &[ArtefactDeclaration] = &[BOUNDARY, INDEX, OWN_VALIDATORS, NATIVE_DOCS];

/// The artefacts a framework declares beyond the boundary and its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameworkArtefacts {
    /// Neither: the framework reads a `validators` link.
    Boundary,
    /// Its own validators, written when the entry gives no `validators` link.
    WithOwnValidators,
    /// The docs of its framework's own OpenAPI generator.
    WithNativeDocs,
    /// Both.
    WithOwnValidatorsAndNativeDocs,
}

/// What sets a framework's metadata.
#[derive(Debug, Clone, Copy)]
pub struct FrameworkRow {
    /// The target's short id.
    pub id: TargetId,
    /// The framework's package in the compatibility data.
    pub package: &'static str,
    /// The artefacts beyond the boundary and its index.
    pub artefacts: FrameworkArtefacts,
    /// What the framework consumes: the `types` link and the `validators` link.
    pub consumes: LinkNeeds,
    /// The fix for `frameworkDocs: off`, for a framework that knows no switch for its own docs.
    pub framework_docs_off_fix: Option<&'static str>,
    /// How the generated relative imports name their modules; the default when absent.
    pub import_specifiers: Option<ImportSpecifierStyle>,
    /// How the app routes the apis of one app.
    pub base_paths: BasePathRouting,
    /// The framework module's own literal refusal codes.
    pub own_refusal_codes: &'static [&'static str],
}

/// The metadata of a Node server target: it reads the operation types through the `types` link
/// and the input validators through the `validators` link, and provides nothing.
#[must_use]
pub const fn node_server_metadata(row: &FrameworkRow) -> TargetMetadata {
    let artefacts = match row.artefacts {
        FrameworkArtefacts::Boundary => BOUNDARY_ARTEFACTS,
        FrameworkArtefacts::WithOwnValidators => BOUNDARY_WITH_OWN_VALIDATORS,
        FrameworkArtefacts::WithNativeDocs => BOUNDARY_WITH_NATIVE_DOCS,
        FrameworkArtefacts::WithOwnValidatorsAndNativeDocs => BOUNDARY_WITH_BOTH,
    };

    TargetMetadata {
        id: row.id,
        role: TargetRole::Server,
        ir_support: IrSupport {
            ir_versions: &[IR_VERSION],
            ir_revision: IR_REVISION,
            kinds: KINDS,
            features: &[],
        },
        artefacts,
        consumes: row.consumes,
        boot_checks: NODE_SERVER_BOOT_CHECKS,
        framework_docs_off_fix: row.framework_docs_off_fix,
        import_specifiers: row.import_specifiers,
        base_paths: row.base_paths,
        runtime_packages: &[SERVER_RUNTIME_PACKAGE],
        compatibility: Some(CompatibilityKey::Server(row.package)),
        refusal_codes: RefusalCodeLists {
            own: Some(row.own_refusal_codes),
            shared: &[
                seampact_family_validators::refusal_code::ALL,
                crate::refusal_code::ALL,
                seampact_plan::refusal_code::ALL,
            ],
        },
        ..TargetMetadata::BASE
    }
}

/// What a framework module's source reads of the entry.
#[derive(Debug, Clone, Copy)]
pub struct FrameworkModuleInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The parsed options.
    pub options: &'run NodeServerOptions,
    /// How the module's relative imports name their modules.
    pub import_specifiers: ImportSpecifierStyle,
    /// The name of the docs module when `nativeDocs` is on, for the framework module to use.
    pub docs_module: Option<&'static str>,
}

/// The source of a framework's module; pushes its refusals.
pub type FrameworkSource =
    fn(&FrameworkModuleInput<'_>, &mut Vec<Refusal>) -> Result<String, TargetFailure>;

/// The source of a framework's docs module, from the document of the api; pushes its refusals.
pub type NativeDocsSource =
    fn(&ContractIr, &NativeDocsContract<'_>, &mut Vec<Refusal>) -> Result<String, TargetFailure>;

/// The docs a framework writes for its own OpenAPI generator, from seampact's document of the api.
#[derive(Debug, Clone, Copy)]
pub struct NativeDocsPlacement {
    /// The module name of the api's docs module, such as `nestjs-docs`, re-exported by the index.
    pub docs_module: &'static str,
    /// The docs module source; it imports the guards from `./native-docs/contract-document.js`.
    pub docs_source: NativeDocsSource,
}

/// The validators in the target's own library, written under `validators/` when the entry gives no
/// `validators` link; pushes its refusals and returns nothing when it refuses.
pub type OwnValidatorsSource = fn(
    &ContractIr,
    &mut Vec<Refusal>,
    ValidatorsOptions,
    ImportSpecifierStyle,
) -> Result<Option<OwnValidators>, TargetFailure>;

/// What a placement's entry refusals read of the entry and its api.
#[derive(Debug, Clone, Copy)]
pub struct PlacementEntry<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The parsed options.
    pub options: &'run NodeServerOptions,
    /// The entry's framework-route check.
    pub framework_routes: &'run FrameworkRouteCheck,
    /// The entry's `mount`.
    pub mount: &'run str,
}

/// Reads the keys `accepted_options` lets the framework own from the entry's options and pushes
/// the refusal of each value it does not take.
pub type OwnOptionsCheck = fn(&JsonObject, &mut Vec<Refusal>);

/// The refusals of what the entry asks and the placement cannot serve, such as a boot check its
/// framework gives no hook for; read before any file is written.
pub type EntryRefusals = fn(&PlacementEntry<'_>) -> Vec<Refusal>;

/// A Node server framework: its metadata and what it adds to the shared boundary files, over the
/// runtime its generated code imports.
#[derive(Debug, Clone, Copy)]
pub struct NodeFramework {
    /// The static metadata, from [`node_server_metadata`].
    pub metadata: TargetMetadata,
    /// The module name of the api's framework module, such as `hono`, re-exported by the index
    /// first.
    pub framework_module: &'static str,
    /// The framework module's source.
    pub framework_source: FrameworkSource,
    /// The docs of the framework's own OpenAPI generator; absent when it has none.
    pub native_docs: Option<NativeDocsPlacement>,
    /// What a handler method takes.
    pub handler_parameters: HandlerParameters,
    /// The validators in the target's own library; absent when the target needs the link.
    pub own_validators: Option<OwnValidatorsSource>,
    /// What the entry's `options` may name beyond the options every Node server target takes.
    pub accepted_options: AcceptedNodeServerOptions,
    /// Reads the keys of `accepted_options.target_keys`; the refusals follow those of the options
    /// every Node server target takes.
    pub check_own_options: Option<OwnOptionsCheck>,
    /// The refusals of what the entry asks and the placement cannot serve.
    pub entry_refusals: Option<EntryRefusals>,
}

impl NodeFramework {
    /// A framework that is its module alone: no docs, no validators of its own, no refusal of the
    /// entry, handlers that take their input only.
    #[must_use]
    pub const fn thin(
        metadata: TargetMetadata,
        framework_module: &'static str,
        framework_source: FrameworkSource,
    ) -> Self {
        Self {
            metadata,
            framework_module,
            framework_source,
            native_docs: None,
            handler_parameters: HandlerParameters::InputOnly,
            own_validators: None,
            accepted_options: AcceptedNodeServerOptions {
                compression: false,
                rules: false,
                target_keys: &[],
            },
            check_own_options: None,
            entry_refusals: None,
        }
    }
}
