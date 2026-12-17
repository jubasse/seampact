//! What a generator declares about itself: id, role, IR support, artefacts, links, checks.

use std::fmt;

use seampact_ir::{IR_REVISION, IR_VERSION, IrSupport};

use crate::{
    ArtefactDeclaration, CompatibilityKey, ImportSpecifierStyle, LinkNeeds, LinkOffers,
    TunableBootCheck,
};

/// The version every generator of this binary reports, the package version of the TypeScript.
pub const GENERATOR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A target's short id, the same in every ecosystem (ADR 0031 "Target ids").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TargetId(&'static str);

impl TargetId {
    /// The id `id`; a registry test checks every id is lowercase kebab-case.
    #[must_use]
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// The id as `use:` writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for TargetId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

/// What a target is to the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetRole {
    /// Serves the contract.
    Server,
    /// Calls the contract.
    Client,
    /// Writes what other targets link to.
    Provider,
}

impl TargetRole {
    /// Every role, in the TypeScript's `TARGET_ROLES` order.
    pub const ALL: [Self; 3] = [Self::Server, Self::Client, Self::Provider];

    /// The role as the TypeScript writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Client => "client",
            Self::Provider => "provider",
        }
    }
}

/// How a server routes the apis of one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BasePathRouting {
    /// Several apis may share or nest base paths.
    Shared,
    /// Each api is routed by its base paths before the boundary runs, so two apis whose mounted
    /// base paths are equal or nested are refused (`exclusiveBasePaths`).
    Exclusive,
}

/// The layout of the source a target writes, where a language has a house formatter the output
/// must pass untouched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CodeStyle {
    /// The layout of the 1.x printers (PSR-12 through Nette for PHP).
    #[default]
    Standard,
    /// PHP laid out as Laravel Pint's default `laravel` preset leaves it.
    LaravelPint,
}

/// What a generator declares about itself; static, so the registry reads it without running
/// anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetMetadata {
    /// The short id.
    pub id: TargetId,
    /// The version the header and the IR support refusals name: [`GENERATOR_VERSION`] for a
    /// first-party generator; a probe keeps its TypeScript twin's.
    pub version: &'static str,
    /// The role.
    pub role: TargetRole,
    /// The IR the target reads.
    pub ir_support: IrSupport<'static>,
    /// The artefacts an app config can switch.
    pub artefacts: &'static [ArtefactDeclaration],
    /// The kinds the target consumes.
    pub consumes: LinkNeeds,
    /// The kinds the target provides.
    pub provides: LinkOffers,
    /// The boot checks an app config entry may tune.
    pub boot_checks: &'static [TunableBootCheck],
    /// The fix stated when the app config sets `frameworkDocs: off` for a target that knows no
    /// switch for its framework's own docs.
    pub framework_docs_off_fix: Option<&'static str>,
    /// How the relative imports of the target's files, and of its linked providers' files for it,
    /// name their modules; `js` when absent.
    pub import_specifiers: Option<ImportSpecifierStyle>,
    /// How the target's code is laid out.
    pub code_style: CodeStyle,
    /// How the server routes the apis of one app.
    pub base_paths: BasePathRouting,
    /// The runtime packages whose installed versions the run planning reads for the target.
    pub runtime_packages: &'static [&'static str],
    /// The target's record in the compatibility data, when it has one.
    pub compatibility: Option<CompatibilityKey>,
    /// The literal refusal codes the target and its libraries can answer.
    pub refusal_codes: RefusalCodeLists,
}

/// The literal refusal codes a target can answer, each list a crate's or a module's
/// `refusal_code::ALL`; the unified refusal list is built from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RefusalCodeLists {
    /// The list of the target's own crate or module; `Some(&[])` when it has no literal code.
    pub own: Option<&'static [&'static str]>,
    /// The lists of its libraries, `seampact_plan::refusal_code::ALL` among them.
    pub shared: &'static [&'static [&'static str]],
}

/// The support of the IR version and revision this build reads, for a target that handles `kinds`
/// and no feature.
#[must_use]
pub const fn current_ir_support(kinds: &'static [&'static str]) -> IrSupport<'static> {
    IrSupport {
        ir_versions: &[IR_VERSION],
        ir_revision: IR_REVISION,
        kinds,
        features: &[],
    }
}

impl TargetMetadata {
    /// The metadata every instance extends (`..TargetMetadata::BASE`): [`GENERATOR_VERSION`],
    /// empty lists, no link, no boot check, shared base paths and no refusal code list (`own` is
    /// `None`, which the unified refusal list test refuses for a registered generator).
    ///
    /// An instance sets `id`, `role` and `ir_support` itself: the base reads no declaration
    /// kind, so a target that forgets `ir_support` refuses every contract.
    pub const BASE: Self = Self {
        id: TargetId::new(""),
        version: GENERATOR_VERSION,
        role: TargetRole::Provider,
        ir_support: current_ir_support(&[]),
        artefacts: &[],
        consumes: LinkNeeds::NONE,
        provides: LinkOffers::NONE,
        boot_checks: &[],
        framework_docs_off_fix: None,
        import_specifiers: None,
        code_style: CodeStyle::Standard,
        base_paths: BasePathRouting::Shared,
        runtime_packages: &[],
        compatibility: None,
        refusal_codes: RefusalCodeLists {
            own: None,
            shared: &[],
        },
    };
}
