//! What a case expects of a header, and the header maps a case writes.

use regress::Regex;
use seampact_json::{JsonReadError, JsonValue};

use crate::member_readers::{array_at, fault, object_at, string_at, string_map_at};

const CHECK_MEMBERS: [&str; 5] = ["equals", "contains", "excludes", "absent", "pattern"];
/// The flags of an ECMAScript pattern with the `u` flag, as contract patterns are read.
const PATTERN_FLAGS: &str = "u";

/// What one header must be.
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
    /// A generated value, matched by an ECMAScript pattern.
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
    /// Why the header `name`, `value` when it is there, is not what the case expects; empty when
    /// it is.
    #[must_use]
    pub fn failures(&self, name: &str, value: Option<&str>) -> Vec<String> {
        let Some(value) = value else {
            return match self {
                Self::Absent | Self::Excludes(_) => Vec::new(),
                Self::Equals(_) | Self::Contains(_) | Self::Pattern(_) => {
                    vec![format!("header '{name}' is absent")]
                }
            };
        };

        let refused =
            |expected: String| format!("header '{name}' is '{value}', expected {expected}");

        match self {
            Self::Equals(text) if value != text => vec![refused(format!("'{text}'"))],
            Self::Contains(parts) => parts
                .iter()
                .filter(|part| !value.contains(part.as_str()))
                .map(|part| refused(format!("to contain '{part}'")))
                .collect(),
            Self::Excludes(text) if value.contains(text.as_str()) => {
                vec![refused(format!("without '{text}'"))]
            }
            Self::Absent => vec![refused("absent".to_owned())],
            Self::Pattern(pattern) if pattern.expression.find(value).is_none() => {
                vec![refused(format!("to match '{}'", pattern.source))]
            }
            Self::Equals(_) | Self::Excludes(_) | Self::Pattern(_) => Vec::new(),
        }
    }

    fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let check = object_at(Some(value), pointer, Some(&CHECK_MEMBERS))?;
        let mut members = check.iter();

        let (Some((name, expected)), None) = (members.next(), members.next()) else {
            let reason = "a header expectation holds one of `equals`, `contains`, `excludes`, \
                          `absent`, `pattern`";

            return Err(fault(pointer, reason.to_owned()));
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
            "absent" => Err(fault(&member_pointer, "`absent` is `true`".to_owned())),
            _ => read_pattern(expected, &member_pointer).map(Self::Pattern),
        }
    }
}

/// The headers at `pointer`, names in lower case, each with a string value.
///
/// # Errors
///
/// The value is no object, a name is not in lower case, or a member is no string.
pub fn header_map_at(
    value: Option<&JsonValue>,
    pointer: &str,
) -> Result<Vec<(String, String)>, JsonReadError> {
    let headers = string_map_at(value, pointer)?;

    for (name, _) in &headers {
        check_header_name(name, pointer)?;
    }

    Ok(headers)
}

/// What each header named at `pointer` must be, in member order.
///
/// # Errors
///
/// The value is no object, a name is not in lower case, or an expectation is not one of
/// `equals`, `contains`, `excludes`, `absent` and `pattern`.
pub fn header_checks_at(
    value: Option<&JsonValue>,
    pointer: &str,
) -> Result<Vec<(String, HeaderCheck)>, JsonReadError> {
    object_at(value, pointer, None)?
        .iter()
        .map(|(name, check)| {
            check_header_name(name, pointer)?;

            let check = HeaderCheck::read(check, &format!("{pointer}/{name}"))?;

            Ok((name.clone(), check))
        })
        .collect()
}

/// Refuses a header name a case does not write in lower case, the form the checks compare.
fn check_header_name(name: &str, pointer: &str) -> Result<(), JsonReadError> {
    let is_lowercase_name = !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');

    if is_lowercase_name {
        return Ok(());
    }

    Err(fault(
        &format!("{pointer}/{name}"),
        "header names are lowercase".to_owned(),
    ))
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
        let reason = "`contains` lists at least one text".to_owned();

        return Err(fault(pointer, reason));
    }

    Ok(parts)
}

fn read_pattern(value: &JsonValue, pointer: &str) -> Result<HeaderPattern, JsonReadError> {
    let source = string_at(Some(value), pointer)?;
    let expression = Regex::with_flags(source, PATTERN_FLAGS)
        .map_err(|error| fault(pointer, format!("'{source}' is no pattern: {error}")))?;

    Ok(HeaderPattern {
        source: source.to_owned(),
        expression,
    })
}
