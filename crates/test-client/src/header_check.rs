use regress::Regex;
use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{array_at, object_at, string_at};

use crate::member_fault::member_fault;

const CHECK_MEMBERS: [&str; 5] = ["equals", "contains", "excludes", "absent", "pattern"];
/// The flags of an ECMAScript pattern with the `u` flag, as contract patterns are read.
const PATTERN_FLAGS: &str = "u";

/// What one request header must be.
#[derive(Debug, Clone)]
pub enum HeaderCheck {
    /// The whole value.
    Equals(String),
    /// Every text, somewhere in the value; never empty.
    Contains(Vec<String>),
    /// A text the value must not hold; a missing header passes.
    Excludes(String),
    /// No such header.
    Absent,
    /// A value the client generates, matched by an ECMAScript pattern.
    Pattern(HeaderPattern),
}

/// A compiled header pattern with the text the case writes.
#[derive(Debug, Clone)]
pub struct HeaderPattern {
    /// The pattern as written.
    pub source: String,
    /// The compiled expression.
    pub expression: Regex,
}

impl HeaderCheck {
    pub(crate) fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let check = object_at(Some(value), pointer, Some(&CHECK_MEMBERS))?;
        let mut members = check.iter();

        let (Some((name, expected)), None) = (members.next(), members.next()) else {
            return Err(member_fault(
                pointer,
                "a header check holds one of `equals`, `contains`, `excludes`, `absent`, `pattern`",
            ));
        };

        let member_pointer = format!("{pointer}/{name}");

        match name.as_str() {
            "equals" => {
                string_at(Some(expected), &member_pointer).map(|text| Self::Equals(text.to_owned()))
            }
            "contains" => read_parts(expected, &member_pointer).map(Self::Contains),
            "excludes" => string_at(Some(expected), &member_pointer)
                .map(|text| Self::Excludes(text.to_owned())),
            "absent" if *expected == JsonValue::Bool(true) => Ok(Self::Absent),
            "absent" => Err(member_fault(&member_pointer, "`absent` is `true`")),
            _ => read_pattern(expected, &member_pointer).map(Self::Pattern),
        }
    }
}

fn read_parts(value: &JsonValue, pointer: &str) -> Result<Vec<String>, JsonReadError> {
    let parts = array_at(Some(value), pointer)?
        .iter()
        .enumerate()
        .map(|(index, part)| {
            string_at(Some(part), &format!("{pointer}/{index}")).map(str::to_owned)
        })
        .collect::<Result<Vec<_>, _>>()?;

    if parts.is_empty() {
        return Err(member_fault(pointer, "`contains` lists at least one text"));
    }

    Ok(parts)
}

fn read_pattern(value: &JsonValue, pointer: &str) -> Result<HeaderPattern, JsonReadError> {
    let source = string_at(Some(value), pointer)?;
    let expression = Regex::with_flags(source, PATTERN_FLAGS)
        .map_err(|error| member_fault(pointer, format!("'{source}' is no pattern: {error}")))?;

    Ok(HeaderPattern {
        source: source.to_owned(),
        expression,
    })
}
