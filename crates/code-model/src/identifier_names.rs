//! The identifiers of IR names and wire names in a language (ADR 0007 sections 4 and 5).

use seampact_diagnostics::InternalError;
use seampact_ir::Name as IrName;
use seampact_naming::{
    IdentifierOptions, Language, Name, NameSource, NamingError, Role, SegmentsOptions,
    SegmentsResult, identifier, segments_of,
};
use seampact_target::{CodeLanguage, TargetFailure};

use crate::language_rules::LanguageRules;

/// The identifier in `rules`' language of the name made of `segments`, its `role` and, for a
/// response, its `status`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a malformed name: the IR holds none, so it is a bug.
pub fn identifier_of(
    rules: &LanguageRules,
    segments: &[String],
    role: Role,
    status: Option<i64>,
) -> Result<String, TargetFailure> {
    let written = checked_identifier_of(rules, segments, role, status)
        .map_err(|error| InternalError::new(error.to_string()))?;
    written.ok_or_else(|| {
        InternalError::new(format!(
            "{} has no identifier for the role {}.",
            rules.language.display_name(),
            role.as_str()
        ))
        .into()
    })
}

/// The identifier of a name, or the naming rule it breaks; `None` for a role the language writes
/// no identifier for. For a caller that refuses a malformed name instead of failing on it.
///
/// # Errors
///
/// [`NamingError`] for a malformed name.
pub(crate) fn checked_identifier_of(
    rules: &LanguageRules,
    segments: &[String],
    role: Role,
    status: Option<i64>,
) -> Result<Option<String>, NamingError> {
    let name = Name {
        segments: segments.to_vec(),
        role,
        status,
    };

    identifier(
        &name,
        naming_language(rules.language),
        &IdentifierOptions::default(),
    )
}

fn naming_language(language: CodeLanguage) -> Language {
    match language {
        CodeLanguage::Php => Language::Php,
        CodeLanguage::Python => Language::Python,
        CodeLanguage::Java => Language::Java,
        CodeLanguage::Go => Language::Go,
    }
}

/// The member identifier of a wire name, or of its `code_name` when it has one; `None` when it
/// yields no segment.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a malformed name.
pub fn member_identifier_of(
    rules: &LanguageRules,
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

    identifier_of(rules, &segments, Role::Member, None).map(Some)
}

/// The segments of a written name; none when it yields no segment.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot split.
pub fn split_wire_name(wire_name: &str) -> Result<Vec<String>, TargetFailure> {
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
    use crate::PHP;

    fn segments(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn an_identifier_follows_the_role_and_escapes_a_reserved_word() {
        assert_eq!(
            identifier_of(&PHP, &segments(&["task", "list"]), Role::Schema, None).as_deref(),
            Ok("TaskList")
        );
        assert_eq!(
            identifier_of(&PHP, &segments(&["due", "date"]), Role::Member, None).as_deref(),
            Ok("dueDate")
        );
        assert_eq!(
            identifier_of(&PHP, &segments(&["list"]), Role::Schema, None).as_deref(),
            Ok("List_")
        );
        assert_eq!(
            identifier_of(&PHP, &segments(&["class"]), Role::Member, None).as_deref(),
            Ok("class")
        );
    }

    #[test]
    fn a_malformed_name_is_an_internal_failure() {
        assert!(matches!(
            identifier_of(&PHP, &segments(&["Bad Segment"]), Role::Member, None),
            Err(TargetFailure::Internal(_))
        ));
        assert!(matches!(
            identifier_of(&PHP, &segments(&["ok"]), Role::Response, None),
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
            member_identifier_of(&PHP, "deadline-date", Some(&code_name)),
            Ok(Some("dueOn".to_owned()))
        );
        assert_eq!(
            member_identifier_of(&PHP, "deadline-date", None),
            Ok(Some("deadlineDate".to_owned()))
        );
    }

    #[test]
    fn a_wire_name_without_a_segment_has_no_member_identifier() {
        assert_eq!(member_identifier_of(&PHP, "$$", None), Ok(None));
        assert_eq!(member_identifier_of(&PHP, "", None), Ok(None));
    }
}
