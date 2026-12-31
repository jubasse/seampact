//! A PHP framework as its family library holds it: the row of data that sets its metadata, and
//! the function that writes its files.

use seampact_code_model::DeclarationIdioms;
use seampact_plan::server_forms::FormRelease;
use seampact_target::{
    BasePathRouting, CodeLanguage, CompatibilityKey, FrameworkDocsOff, GenerateInput, Generated,
    RefusalCodeLists, TargetFailure, TargetId, TargetMetadata, TargetRole, TunableBootCheck,
    current_ir_support,
};

use crate::artefact_switches::{
    ArtefactSwitches, NativeAccessRelease, PENDING_ARTEFACTS, RELEASED_ARTEFACTS,
};
use crate::declaration_idioms::{PhpTargetIdioms, php_declaration_idioms};
use crate::generate_prelude::PhpPlan;
use crate::handler_access_placement::HandlerAccessPlacement;
use crate::options::PhpOptions;
use crate::runtime_classes::RuntimePackage;

/// The declaration kinds a PHP server target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The boot checks a PHP server target generates that its app config entry may tune.
const PHP_SERVER_BOOT_CHECKS: &[TunableBootCheck] =
    &[TunableBootCheck::FrameworkRoutes, TunableBootCheck::Hooks];

/// What a PHP target's generate function reads of the entry.
#[derive(Debug, Clone, Copy)]
pub struct PhpGenerateInput<'run> {
    /// The entry's generate input, with the shared options parsed.
    pub input: &'run GenerateInput<'run, PhpOptions>,
    /// What the prelude planned.
    pub plan: &'run PhpPlan,
}

/// The function that writes a PHP target's files, after the prelude and its refusal gate.
pub type PhpGenerate = fn(&PhpGenerateInput<'_>) -> Result<Generated, TargetFailure>;

/// What sets a PHP framework target's metadata and what differs between the targets.
#[derive(Debug, Clone, Copy)]
pub struct PhpFrameworkRow {
    /// The target's short id.
    pub id: TargetId,
    /// The Composer package of the target's record in the compatibility data.
    pub compatibility_package: &'static str,
    /// The release that brings the boot check and the hooks access, such as `symfony-2`; `None`
    /// once the target generates them.
    pub boundary_release: Option<&'static str>,
    /// What brings native access, `accessHooks: false`.
    pub native_access_release: NativeAccessRelease,
    /// The arrival of each form the target brings later.
    pub releases: &'static [FormRelease],
    /// Where the handler gets the principal and the scopes.
    pub handler_access_placement: HandlerAccessPlacement,
    /// What differs in the declarations the target writes.
    pub idioms: PhpTargetIdioms,
    /// The target's own runtime classes.
    pub runtime: &'static RuntimePackage,
    /// The option keys the target reads itself, beside the shared ones.
    pub own_option_keys: &'static [&'static str],
    /// The target's own literal refusal codes.
    pub own_refusal_codes: &'static [&'static str],
    /// How the framework routes the apis of one app.
    pub base_paths: BasePathRouting,
    /// The fix for `frameworkDocs: off`, for a framework that knows no switch for its own docs.
    pub framework_docs_off_fix: Option<&'static str>,
    /// Writes the target's files.
    pub generate: PhpGenerate,
}

impl PhpFrameworkRow {
    /// The declaration idioms of the target.
    #[must_use]
    pub const fn declaration_idioms(&self) -> DeclarationIdioms {
        php_declaration_idioms(self.handler_access_placement, &self.idioms)
    }

    /// The artefact switches of the target.
    #[must_use]
    pub const fn artefact_switches(&self) -> ArtefactSwitches {
        ArtefactSwitches::new(self.boundary_release, self.native_access_release)
    }
}

/// The metadata of a PHP server target: it reads the IR alone, consumes and provides no link.
#[must_use]
pub const fn php_server_metadata(row: &PhpFrameworkRow) -> TargetMetadata {
    let artefacts = if row.boundary_release.is_none() {
        RELEASED_ARTEFACTS
    } else {
        PENDING_ARTEFACTS
    };

    TargetMetadata {
        id: row.id,
        role: TargetRole::Server,
        ir_support: current_ir_support(KINDS),
        artefacts,
        boot_checks: PHP_SERVER_BOOT_CHECKS,
        framework_docs_off: FrameworkDocsOff::Refused {
            fix: row.framework_docs_off_fix,
        },
        base_paths: row.base_paths,
        compatibility: Some(CompatibilityKey::Native {
            language: CodeLanguage::Php,
            package: row.compatibility_package,
        }),
        refusal_codes: RefusalCodeLists {
            own: Some(row.own_refusal_codes),
            shared: &[seampact_plan::refusal_code::ALL, crate::refusal_code::ALL],
        },
        ..TargetMetadata::BASE
    }
}

/// A PHP framework: its metadata and its row.
#[derive(Debug, Clone, Copy)]
pub struct PhpFramework {
    /// The static metadata, from [`php_server_metadata`].
    pub metadata: TargetMetadata,
    /// The row the metadata comes from.
    pub row: PhpFrameworkRow,
}

impl PhpFramework {
    /// The framework of `row`.
    #[must_use]
    pub const fn new(row: PhpFrameworkRow) -> Self {
        Self {
            metadata: php_server_metadata(&row),
            row,
        }
    }
}
