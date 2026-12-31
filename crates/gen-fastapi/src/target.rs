//! The `fastapi` target as the registry holds it: its framework row over the Python server adapter.

use seampact_family_python::{PythonFramework, PythonFrameworkRow, PythonServer};
use seampact_target::{FrameworkDocsOff, TargetId};

use crate::generate::generate_fastapi;

/// The target's id and the distribution of its record in the compatibility data.
pub(crate) const FASTAPI_ID: TargetId = TargetId::new("fastapi");
pub(crate) const COMPATIBILITY_PACKAGE: &str = "pypi:seampact-fastapi";

const FASTAPI_ROW: PythonFrameworkRow = PythonFrameworkRow {
    id: FASTAPI_ID,
    compatibility_package: COMPATIBILITY_PACKAGE,
    own_refusal_codes: &[],
    framework_docs_off: FrameworkDocsOff::Switched,
    generate: generate_fastapi,
};

/// The `FastAPI` framework: its row and the metadata it sets.
pub static FASTAPI_FRAMEWORK: PythonFramework = PythonFramework::new(FASTAPI_ROW);

/// The `FastAPI` target, the instance the registry holds.
pub static FASTAPI: PythonServer = PythonServer {
    framework: &FASTAPI_FRAMEWORK,
};
