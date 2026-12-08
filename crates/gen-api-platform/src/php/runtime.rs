//! The classes of the `seampact/api-platform` runtime the generated code names.

use seampact_family_php::{API_PLATFORM_RUNTIME, RuntimeClasses};
use seampact_target::TargetFailure;

const RUNTIME: RuntimeClasses = RuntimeClasses::new(&API_PLATFORM_RUNTIME);

/// The full name of the API Platform runtime class `simple_name`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when no runtime package holds the class.
pub(crate) fn runtime_class(simple_name: &str) -> Result<String, TargetFailure> {
    RUNTIME.name(simple_name)
}
