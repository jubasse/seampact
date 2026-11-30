//! A TypeScript union type of printed members, `never` when it has none.

use crate::string_literal::string_literal;

/// The type with no value: an empty union.
pub const NEVER_TYPE: &str = "never";

/// The separator of a union's members.
const UNION_SEPARATOR: &str = " | ";

/// The union of `members`, each already a printed type, or [`NEVER_TYPE`] when there is none.
#[must_use]
pub fn union_or_never(members: &[String]) -> String {
    if members.is_empty() {
        return NEVER_TYPE.to_owned();
    }

    members.join(UNION_SEPARATOR)
}

/// The union of the string literal types of `values`, or [`NEVER_TYPE`] when there is none.
#[must_use]
pub fn literal_union<Text: AsRef<str>>(values: &[Text]) -> String {
    let literals: Vec<String> = values
        .iter()
        .map(|value| string_literal(value.as_ref()))
        .collect();

    union_or_never(&literals)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_union_is_never() {
        assert_eq!(union_or_never(&[]), NEVER_TYPE);
        assert_eq!(literal_union::<&str>(&[]), NEVER_TYPE);
    }

    #[test]
    fn members_join_with_a_bar() {
        assert_eq!(
            union_or_never(&["{ status: 200 }".to_owned(), "{ status: 204 }".to_owned()]),
            "{ status: 200 } | { status: 204 }"
        );
        assert_eq!(literal_union(&["asc", "desc"]), r#""asc" | "desc""#);
    }
}
