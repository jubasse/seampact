//! The `{{...}}` placeholders of a case: credentials, captured values and generated values.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::time::{SystemTime, UNIX_EPOCH};

use seampact_json::{JsonValue, stringify_json};

use crate::harness_error::HarnessError;
use crate::utc_instant::utc_instant;

const UUID_PREFIX: &str = "uuid:";
const DEADLINE_PREFIX: &str = "deadline:";
const FILLER_PREFIX: &str = "filler:";
const FILLER_CHARACTER: &str = "a";
/// The longest string the TypeScript suite can build (the V8 limit), in characters.
const LONGEST_FILLER: usize = 536_870_888;

/// The values one case reads: the named variables and one generated UUID per label.
///
/// `{{uuid:key}}` is therefore the same value in every step of a case.
#[derive(Debug, Clone, Default)]
pub struct Placeholders {
    variables: BTreeMap<String, JsonValue>,
    uuids: BTreeMap<String, String>,
}

/// Whether a text is one placeholder and nothing else.
#[must_use]
pub fn is_whole_placeholder(text: &str) -> bool {
    matches!(next_placeholder(text), Some(("", _, "")))
}

impl Placeholders {
    /// The scope of a case, seeded with its credentials.
    #[must_use]
    pub fn new(variables: impl IntoIterator<Item = (String, JsonValue)>) -> Self {
        Self {
            variables: variables.into_iter().collect(),
            uuids: BTreeMap::new(),
        }
    }

    /// Keeps a value a later step reads by name; it replaces a variable of the same name.
    pub fn capture(&mut self, name: String, value: JsonValue) {
        self.variables.insert(name, value);
    }

    /// Fills every string of a value; object keys are left as written.
    ///
    /// A string that is one placeholder alone takes the variable's JSON value.
    ///
    /// # Errors
    ///
    /// A placeholder no variable or generator answers.
    pub fn fill(&mut self, value: &JsonValue) -> Result<JsonValue, HarnessError> {
        match value {
            JsonValue::String(text) => self.fill_string(text),
            JsonValue::Array(items) => items
                .iter()
                .map(|item| self.fill(item))
                .collect::<Result<_, _>>()
                .map(JsonValue::Array),
            JsonValue::Object(object) => object
                .iter()
                .map(|(name, item)| Ok((name.clone(), self.fill(item)?)))
                .collect::<Result<_, _>>()
                .map(JsonValue::Object),
            JsonValue::Null | JsonValue::Bool(_) | JsonValue::Number(_) => Ok(value.clone()),
        }
    }

    /// Replaces each placeholder of a text by the text of its value.
    ///
    /// # Errors
    ///
    /// A placeholder no variable or generator answers.
    pub fn fill_text(&mut self, text: &str) -> Result<String, HarnessError> {
        let mut filled = String::with_capacity(text.len());
        let mut rest = text;

        while let Some((before, expression, after)) = next_placeholder(rest) {
            filled.push_str(before);
            filled.push_str(&self.resolve_text(expression)?);
            rest = after;
        }

        filled.push_str(rest);

        Ok(filled)
    }

    fn fill_string(&mut self, text: &str) -> Result<JsonValue, HarnessError> {
        if let Some(("", expression, "")) = next_placeholder(text) {
            return self.resolve(expression.trim());
        }

        self.fill_text(text).map(JsonValue::String)
    }

    fn resolve_text(&mut self, expression: &str) -> Result<String, HarnessError> {
        Ok(match self.resolve(expression.trim())? {
            JsonValue::String(text) => text,
            value => stringify_json(&value),
        })
    }

    fn resolve(&mut self, name: &str) -> Result<JsonValue, HarnessError> {
        if let Some(label) = name.strip_prefix(UUID_PREFIX) {
            return self.uuid(label).map(JsonValue::String);
        }

        if let Some(milliseconds) = name.strip_prefix(DEADLINE_PREFIX) {
            return deadline(milliseconds).map(JsonValue::String);
        }

        if let Some(length) = name.strip_prefix(FILLER_PREFIX) {
            return filler(length).map(JsonValue::String);
        }

        self.variables
            .get(name)
            .cloned()
            .ok_or_else(|| HarnessError::UnknownPlaceholder {
                name: name.to_owned(),
                known: self.variables.keys().cloned().collect(),
            })
    }

    fn uuid(&mut self, label: &str) -> Result<String, HarnessError> {
        match self.uuids.entry(label.to_owned()) {
            Entry::Occupied(known) => Ok(known.get().clone()),
            Entry::Vacant(free) => Ok(free.insert(random_uuid()?).clone()),
        }
    }
}

/// The text before the first placeholder, its expression and the text after it.
fn next_placeholder(text: &str) -> Option<(&str, &str, &str)> {
    text.char_indices().find_map(|(start, _)| {
        let (before, from_start) = text.split_at(start);
        let inside = from_start.strip_prefix("{{")?;
        let (expression, closing) = inside.split_at(inside.find(['{', '}'])?);
        let after = closing.strip_prefix("}}")?;

        (!expression.is_empty()).then_some((before, expression, after))
    })
}

/// A random version 4 UUID.
fn random_uuid() -> Result<String, HarnessError> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(HarnessError::NoRandomness)?;

    let random = u128::from_be_bytes(bytes);
    let versioned = (random & !(0xF << 76)) | (0x4 << 76);
    let variant = (versioned & !(0x3 << 62)) | (0x2 << 62);
    let hex = format!("{variant:032x}");

    let (time_low, rest) = hex.split_at(8);
    let (time_middle, rest) = rest.split_at(4);
    let (time_high, rest) = rest.split_at(4);
    let (clock, node) = rest.split_at(4);

    Ok(format!(
        "{time_low}-{time_middle}-{time_high}-{clock}-{node}"
    ))
}

/// The UTC date-time `milliseconds` from now, before now when negative.
fn deadline(milliseconds: &str) -> Result<String, HarnessError> {
    let digits = milliseconds.strip_prefix('-').unwrap_or(milliseconds);

    if !is_digits(digits) {
        return Err(HarnessError::PlaceholderArgument {
            placeholder: format!("{DEADLINE_PREFIX}{milliseconds}"),
            unit: "milliseconds",
        });
    }

    let now = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => i128::try_from(since.as_millis()),
        Err(before) => i128::try_from(before.duration().as_millis()).map(|elapsed| -elapsed),
    };

    now.ok()
        .zip(milliseconds.parse::<i128>().ok())
        .and_then(|(now, offset)| now.checked_add(offset))
        .and_then(utc_instant)
        .ok_or_else(|| HarnessError::PlaceholderRange {
            placeholder: format!("{DEADLINE_PREFIX}{milliseconds}"),
            limit: "a date-time has a year from 0000 to 9999",
        })
}

/// A text of `length` ASCII characters, for a body above a size limit.
fn filler(length: &str) -> Result<String, HarnessError> {
    if !is_digits(length) {
        return Err(HarnessError::PlaceholderArgument {
            placeholder: format!("{FILLER_PREFIX}{length}"),
            unit: "characters",
        });
    }

    length
        .parse::<usize>()
        .ok()
        .filter(|count| *count <= LONGEST_FILLER)
        .map(|count| FILLER_CHARACTER.repeat(count))
        .ok_or_else(|| HarnessError::PlaceholderRange {
            placeholder: format!("{FILLER_PREFIX}{length}"),
            limit: "a filler has at most 536870888 characters",
        })
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}
