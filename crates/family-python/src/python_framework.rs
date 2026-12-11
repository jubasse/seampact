//! A Python framework as its family library holds it: the row of data that sets its metadata, and
//! the function that writes its files.

use seampact_plan::Collected;
use seampact_plan::server_forms::KeptForms;
use seampact_target::{
    BasePathRouting, CodeLanguage, CompatibilityKey, GenerateInput, Generated, RefusalCodeLists,
    TargetFailure, TargetId, TargetMetadata, TargetRole, TunableBootCheck, current_ir_support,
};

use crate::python_artefacts::PYTHON_SERVER_ARTEFACTS;
use crate::python_options::PythonOptions;

/// The declaration kinds a Python server target reads.
const KINDS: &[&str] = &["httpOperation"];

/// The boot checks a Python server target generates that its app config entry may tune.
const PYTHON_SERVER_BOOT_CHECKS: &[TunableBootCheck] =
    &[TunableBootCheck::FrameworkRoutes, TunableBootCheck::Hooks];

/// What a Python target's generate function reads of the entry.
#[derive(Debug, Clone, Copy)]
pub struct PythonGenerateInput<'run> {
    /// The entry's generate input, with the options as the entry wrote them.
    pub input: &'run GenerateInput<'run, PythonOptions>,
    /// The forms the entry keeps, with the refusals of the forms no Python target serves; the
    /// target adds them to its own, so one run reports every refusal.
    pub kept: &'run Collected<KeptForms>,
}

/// The function that writes a Python target's files.
pub type PythonGenerate = fn(&PythonGenerateInput<'_>) -> Result<Generated, TargetFailure>;

/// What sets a Python framework target's metadata and what differs between the targets.
#[derive(Debug, Clone, Copy)]
pub struct PythonFrameworkRow {
    /// The target's short id.
    pub id: TargetId,
    /// The distribution of the target's record in the compatibility data.
    pub compatibility_package: &'static str,
    /// The target's own literal refusal codes.
    pub own_refusal_codes: &'static [&'static str],
    /// The fix for `frameworkDocs: off`, for a framework that knows no switch for its own docs.
    pub framework_docs_off_fix: Option<&'static str>,
    /// Writes the target's files.
    pub generate: PythonGenerate,
}

/// The metadata of a Python server target: it reads the IR alone, consumes and provides no link.
#[must_use]
pub const fn python_server_metadata(row: &PythonFrameworkRow) -> TargetMetadata {
    TargetMetadata {
        id: row.id,
        role: TargetRole::Server,
        ir_support: current_ir_support(KINDS),
        artefacts: PYTHON_SERVER_ARTEFACTS,
        boot_checks: PYTHON_SERVER_BOOT_CHECKS,
        framework_docs_off_fix: row.framework_docs_off_fix,
        base_paths: BasePathRouting::Shared,
        compatibility: Some(CompatibilityKey::Native {
            language: CodeLanguage::Python,
            package: row.compatibility_package,
        }),
        refusal_codes: RefusalCodeLists {
            own: Some(row.own_refusal_codes),
            shared: &[seampact_plan::refusal_code::ALL, crate::refusal_code::ALL],
        },
        ..TargetMetadata::BASE
    }
}

/// A Python framework: its metadata and its row.
#[derive(Debug, Clone, Copy)]
pub struct PythonFramework {
    /// The static metadata, from [`python_server_metadata`].
    pub metadata: TargetMetadata,
    /// The row the metadata comes from.
    pub row: PythonFrameworkRow,
}

impl PythonFramework {
    /// The framework of `row`.
    #[must_use]
    pub const fn new(row: PythonFrameworkRow) -> Self {
        Self {
            metadata: python_server_metadata(&row),
            row,
        }
    }
}
