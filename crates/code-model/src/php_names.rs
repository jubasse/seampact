//! The PHP identifiers of IR names and wire names (ADR 0007 sections 4 and 5, PHP column).

use seampact_diagnostics::InternalError;
use seampact_ir::Name as IrName;
use seampact_naming::{
    IdentifierOptions, Language, Name, NameSource, NamingError, Role, SegmentsOptions,
    SegmentsResult, identifier, segments_of,
};
use seampact_target::TargetFailure;

/// The PHP identifier of the name made of `segments`, its `role` and, for a response, its
/// `status`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a malformed name: the IR holds none, so it is a bug.
pub fn php_identifier(
    segments: &[String],
    role: Role,
    status: Option<i64>,
) -> Result<String, TargetFailure> {
    let written = checked_php_identifier(segments, role, status)
        .map_err(|error| InternalError::new(error.to_string()))?;
    written.ok_or_else(|| {
        InternalError::new(format!(
            "PHP has no identifier for the role {}.",
            role.as_str()
        ))
        .into()
    })
}

/// The PHP identifier of a name, or the naming rule it breaks; `None` for a role PHP writes no
/// identifier for. For a caller that refuses a malformed name instead of failing on it.
///
/// # Errors
///
/// [`NamingError`] for a malformed name.
pub(crate) fn checked_php_identifier(
    segments: &[String],
    role: Role,
    status: Option<i64>,
) -> Result<Option<String>, NamingError> {
    let name = Name {
        segments: segments.to_vec(),
        role,
        status,
    };

    identifier(&name, Language::Php, &IdentifierOptions::default())
}

/// The member identifier of a wire name, or of its `code_name` when it has one; `None` when it
/// yields no segment.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a malformed name.
pub fn php_member_identifier(
    wire_name: &str,
    code_name: Option<&IrName>,
) -> Result<Option<String>, TargetFailure> {
    let segments = match code_name {
        Some(code_name) => code_name.segments.clone(),
        None => split_wire_name(wire_name)?,
    };

    if segments.is_empty() {
        return Ok(None);
    }

    php_identifier(&segments, Role::Member, None).map(Some)
}

/// The segments of a written name; none when it yields no segment.
pub(crate) fn split_wire_name(wire_name: &str) -> Result<Vec<String>, TargetFailure> {
    let split = segments_of(wire_name, NameSource::Name, &SegmentsOptions::default())
        .map_err(|error| InternalError::new(error.to_string()))?;

    match split {
        SegmentsResult::Segments(segments) => Ok(segments),
        SegmentsResult::NoSegment => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::NameRole;

    use super::*;

    fn segments(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn an_identifier_follows_the_role_and_escapes_a_reserved_word() {
        assert_eq!(
            php_identifier(&segments(&["task", "list"]), Role::Schema, None).as_deref(),
            Ok("TaskList")
        );
        assert_eq!(
            php_identifier(&segments(&["due", "date"]), Role::Member, None).as_deref(),
            Ok("dueDate")
        );
        assert_eq!(
            php_identifier(&segments(&["list"]), Role::Schema, None).as_deref(),
            Ok("List_")
        );
        assert_eq!(
            php_identifier(&segments(&["class"]), Role::Member, None).as_deref(),
            Ok("class")
        );
    }

    #[test]
    fn a_malformed_name_is_an_internal_failure() {
        assert!(matches!(
            php_identifier(&segments(&["Bad Segment"]), Role::Member, None),
            Err(TargetFailure::Internal(_))
        ));
        assert!(matches!(
            php_identifier(&segments(&["ok"]), Role::Response, None),
            Err(TargetFailure::Internal(_))
        ));
    }

    #[test]
    fn a_member_takes_its_code_name_segments_before_the_wire_name() {
        let code_name = IrName {
            segments: segments(&["due", "on"]),
            role: NameRole::Member,
            status: None,
        };

        assert_eq!(
            php_member_identifier("deadline-date", Some(&code_name)),
            Ok(Some("dueOn".to_owned()))
        );
        assert_eq!(
            php_member_identifier("deadline-date", None),
            Ok(Some("deadlineDate".to_owned()))
        );
    }

    #[test]
    fn a_wire_name_without_a_segment_has_no_member_identifier() {
        assert_eq!(php_member_identifier("$$", None), Ok(None));
        assert_eq!(php_member_identifier("", None), Ok(None));
    }
}
