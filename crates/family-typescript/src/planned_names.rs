//! Planned names: a layout's lookups, the TypeScript type name of a declared name, and the
//! export names of one module.

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

use indexmap::{Equivalent, IndexMap};
use seampact_diagnostics::InternalError;
use seampact_ir::Name;
use seampact_naming::{IdentifierOptions, Language, assert_role, derive_name, identifier};
use seampact_target::{IrLocation, Refusal, TargetFailure, refuse_unknown_value_at};

use crate::refusal_code;

/// The planned name of `key`; the layout holds every id of the IR it was planned from.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `names` has no entry for `key`.
pub fn require_name<'names, Key, Value, Query>(
    names: &'names IndexMap<Key, Value>,
    key: &Query,
) -> Result<&'names Value, TargetFailure>
where
    Key: Hash + Eq,
    Query: ?Sized + Hash + Equivalent<Key> + fmt::Display,
{
    names
        .get(key)
        .ok_or_else(|| InternalError::new(format!("no planned name for {key}")).into())
}

/// The TypeScript type name of a declared name (ADR 0007); an unknown role is refused at
/// `location` and gives an empty name.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot derive.
pub fn declared_type_identifier(
    name: &Name,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let role_text = name.role.as_str();

    let Ok(role) = assert_role(role_text) else {
        refusals.push(refuse_unknown_value_at(
            &location.below(&["role"]),
            role_text,
        ));

        return Ok(String::new());
    };

    let derived = derive_name(&name.segments, role, name.status)
        .map_err(|error| internal_naming_error(&error))?;

    type_script_identifier(&derived)
}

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

fn internal_naming_error(error: &seampact_naming::NamingError) -> TargetFailure {
    InternalError::new(error.to_string()).into()
}

/// The names one module exports; a second export of one name is refused, naming both members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportNames {
    module: String,
    claimed: HashMap<String, String>,
}

impl ExportNames {
    /// No name claimed yet in `module`.
    #[must_use]
    pub fn new(module: impl Into<String>) -> Self {
        Self {
            module: module.into(),
            claimed: HashMap::new(),
        }
    }

    /// Claims `export_name` for the member at `location`, or refuses it when another member has
    /// it.
    pub fn claim(&mut self, export_name: &str, location: &IrLocation, refusals: &mut Vec<Refusal>) {
        let Some(first) = self.claimed.get(export_name) else {
            self.claimed
                .insert(export_name.to_owned(), location.member.clone());

            return;
        };

        refusals.push(
            Refusal::new(
                refusal_code::EXPORT_NAME_DUPLICATE,
                format!(
                    "The name '{export_name}' of {} is already the name of {first} in the module '{}'.",
                    location.member, self.module
                ),
                "Rename one of the two in the contract so that their names differ.",
            )
            .with_member(&location.member)
            .with_operation(location.operation.clone()),
        );
    }
}
