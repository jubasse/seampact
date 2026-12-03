//! The TypeScript identifier of a derived type name, and the internal failure of a naming error.

use seampact_diagnostics::InternalError;
use seampact_naming::{IdentifierOptions, Language, identifier};
use seampact_target::TargetFailure;

/// The TypeScript identifier of a derived type name.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a role with no TypeScript identifier or a malformed name.
pub fn type_script_identifier(name: &seampact_naming::Name) -> Result<String, TargetFailure> {
    let type_name = identifier(name, Language::TypeScript, &IdentifierOptions::default())
        .map_err(|error| internal_naming_error(&error))?;

    // Every type role has a TypeScript identifier (ADR 0007 section 4).
    type_name.ok_or_else(|| {
        InternalError::new(format!(
            "the role {} has no TypeScript identifier",
            name.role.as_str()
        ))
        .into()
    })
}

/// The internal failure of a naming error.
pub fn internal_naming_error(error: &seampact_naming::NamingError) -> TargetFailure {
    InternalError::new(error.to_string()).into()
}
