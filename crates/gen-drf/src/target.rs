//! The `drf` target as the registry holds it: its framework row over the Python server adapter.

use seampact_family_python::{PythonFramework, PythonFrameworkRow, PythonServer};
use seampact_target::{FrameworkDocsOff, TargetId};

use crate::generate::generate_drf;

/// The target's id and the distribution of its record in the compatibility data.
pub(crate) const DRF_ID: TargetId = TargetId::new("drf");
pub(crate) const COMPATIBILITY_PACKAGE: &str = "pypi:seampact-drf";

const FRAMEWORK_DOCS_OFF_FIX: &str = "Remove `frameworkDocs: off` from the entry and remove the app's own schema view from its URLconf.";

const DRF_ROW: PythonFrameworkRow = PythonFrameworkRow {
    id: DRF_ID,
    compatibility_package: COMPATIBILITY_PACKAGE,
    own_refusal_codes: &[],
    framework_docs_off: FrameworkDocsOff::Refused {
        fix: Some(FRAMEWORK_DOCS_OFF_FIX),
    },
    generate: generate_drf,
};

/// The `DRF` framework: its row and the metadata it sets.
pub static DRF_FRAMEWORK: PythonFramework = PythonFramework::new(DRF_ROW);

/// The `DRF` target, the instance the registry holds.
pub static DRF: PythonServer = PythonServer {
    framework: &DRF_FRAMEWORK,
};
