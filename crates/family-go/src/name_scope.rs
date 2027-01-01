//! The names one Go package or struct already holds.

use std::collections::HashMap;

use seampact_diagnostics::InternalError;
use seampact_ir::Name as IrName;
use seampact_naming::{IdentifierOptions, Language, Name, NamingError, Role, identifier};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

/// The refusal code of two items of one scope that give one Go name.
pub(crate) const COLLISION_CODE: &str = "name.collision";
/// The refusal code of a name with no word to write an identifier from.
const NO_SEGMENT_CODE: &str = "name.segment.missing";
/// The refusal code of a name ADR 0007 builds no identifier from.
const INVALID_CODE: &str = "name.invalid";

/// The names of a package or a struct, each with what took it. Go has one scope for the types and the constants of a
/// package.
#[derive(Debug, Default)]
pub(crate) struct NameScope {
    taken: HashMap<String, Owner>,
}

#[derive(Debug)]
struct Owner {
    kind: &'static str,
    at: IrLocation,
}

impl NameScope {
    /// Takes `written` for the item of `kind` at `at`. A name already taken is refused, naming both.
    pub(crate) fn take(
        &mut self,
        kind: &'static str,
        written: &str,
        at: IrLocation,
        refusals: &mut Refusals,
    ) {
        if let Some(earlier) = self.taken.get(written) {
            refusals.add(
                COLLISION_CODE,
                format!(
                    "The {} at {} and the {kind} at {} both give the Go name '{written}'.",
                    earlier.kind,
                    place_text(&earlier.at),
                    place_text(&at)
                ),
                "Rename one of them in the contract, or give one a `codeName`.",
                &at,
            );

            return;
        }

        self.taken.insert(written.to_owned(), Owner { kind, at });
    }
}

/// The place `at`, with its operation, since each operation has its own `/name`.
fn place_text(at: &IrLocation) -> String {
    match &at.operation {
        Some(operation) => format!("{} of the operation '{operation}'", at.member),
        None => at.member.clone(),
    }
}

/// The Go identifier of a name the contract plans; none when it is refused.
pub(crate) fn planned_identifier(
    options: &IdentifierOptions,
    name: &IrName,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Option<String> {
    let Ok(role) = name.role.as_str().parse::<Role>() else {
        refusals.unknown_value(&at.below(&["role"]), name.role.as_str());

        return None;
    };

    match go_identifier(options, name.segments.clone(), role, name.status) {
        Ok(written) => written,
        Err(error) => {
            refusals.inconsistent(
                INVALID_CODE,
                &format!("The name is not one ADR 0007 builds an identifier from ({error})"),
                at,
            );

            None
        }
    }
}

/// The Go identifier of the item of `kind` the contract calls `wire_name`; none when it has no word, which is refused.
pub(crate) fn wire_identifier(
    options: &IdentifierOptions,
    kind: &str,
    wire_name: &str,
    segments: Vec<String>,
    role: Role,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<String>, TargetFailure> {
    status_identifier(options, kind, wire_name, segments, role, None, at, refusals)
}

/// [`wire_identifier`], for a name that ends with the `status` of a response.
pub(crate) fn status_identifier(
    options: &IdentifierOptions,
    kind: &str,
    wire_name: &str,
    segments: Vec<String>,
    role: Role,
    status: Option<i64>,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<String>, TargetFailure> {
    if segments.is_empty() {
        refusals.inconsistent(
            NO_SEGMENT_CODE,
            &format!("The {kind} '{wire_name}' has no name segment"),
            at,
        );

        return Ok(None);
    }

    let written = go_identifier(options, segments, role, status)
        .map_err(|error| InternalError::new(error.to_string()))?;

    Ok(written)
}

fn go_identifier(
    options: &IdentifierOptions,
    segments: Vec<String>,
    role: Role,
    status: Option<i64>,
) -> Result<Option<String>, NamingError> {
    let name = Name {
        segments,
        role,
        status,
    };

    identifier(&name, Language::Go, options)
}
