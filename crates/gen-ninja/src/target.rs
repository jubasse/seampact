//! The `ninja` target as the registry holds it: its framework row over the Python server adapter.

use seampact_family_python::{PythonFramework, PythonFrameworkRow, PythonServer};
use seampact_target::{FrameworkDocsOff, TargetId};

use crate::generate::generate_ninja;
use crate::views_mode::OPTIONS_VIEWS_INVALID;

/// The target's id and the distribution of its record in the compatibility data.
pub(crate) const NINJA_ID: TargetId = TargetId::new("ninja");
pub(crate) const COMPATIBILITY_PACKAGE: &str = "pypi:seampact-ninja";

const FRAMEWORK_DOCS_OFF_FIX: &str = "Remove `frameworkDocs: off` from the entry and switch Ninja's own docs off in the app: `NinjaAPI(docs_url=None, openapi_url=None)`.";

const NINJA_ROW: PythonFrameworkRow = PythonFrameworkRow {
    id: NINJA_ID,
    compatibility_package: COMPATIBILITY_PACKAGE,
    own_refusal_codes: &[OPTIONS_VIEWS_INVALID],
    framework_docs_off: FrameworkDocsOff::Refused {
        fix: Some(FRAMEWORK_DOCS_OFF_FIX),
    },
    generate: generate_ninja,
};

/// The `Ninja` framework: its row and the metadata it sets.
pub static NINJA_FRAMEWORK: PythonFramework = PythonFramework::new(NINJA_ROW);

/// The `Ninja` target, the instance the registry holds.
pub static NINJA: PythonServer = PythonServer {
    framework: &NINJA_FRAMEWORK,
};
