//! How the contract writes a parameter as text, and the value that text decodes to.

use serde_json::Value;

use crate::json_number;

/// Between the items of a list written as one value.
const LIST_SEPARATOR: char = ',';

/// How one value is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ScalarDecoding {
    /// As is.
    Text,
    /// As a JSON number.
    Number,
    /// As `true` or `false`.
    Boolean,
}

impl ScalarDecoding {
    /// The value of a text already percent-decoded.
    ///
    /// A text that does not decode stays text, so the validation reports it with every other issue.
    pub(crate) fn decode(self, text: &str) -> Value {
        let decoded = match (self, text) {
            (Self::Number, _) => json_number::parse(text),
            (Self::Boolean, "true") => Some(Value::Bool(true)),
            (Self::Boolean, "false") => Some(Value::Bool(false)),
            (Self::Text | Self::Boolean, _) => None,
        };

        decoded.unwrap_or_else(|| Value::from(text))
    }
}

/// How a parameter is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WireDecoding {
    /// One value.
    One(ScalarDecoding),
    /// A list in one value, its items separated by commas (`tag=a,b`).
    CommaList(ScalarDecoding),
    /// A query list with one member per item (`tag=a&tag=b`).
    RepeatedList(ScalarDecoding),
}

/// A parameter the contract declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ParameterRule {
    pub(crate) name: &'static str,
    pub(crate) decoding: WireDecoding,
}

impl ParameterRule {
    /// A parameter by its declared name, in lower case for a header.
    #[must_use]
    pub const fn new(name: &'static str, decoding: WireDecoding) -> Self {
        Self { name, decoding }
    }

    /// The value of one occurrence of the parameter; for a repeated list, one of its items.
    ///
    /// A comma list is split while still encoded, so an encoded comma belongs to its item.
    pub(crate) fn decode(&self, encoded: &str, decode_text: impl Fn(&str) -> String) -> Value {
        match self.decoding {
            WireDecoding::One(scalar) | WireDecoding::RepeatedList(scalar) => {
                scalar.decode(&decode_text(encoded))
            }
            WireDecoding::CommaList(_) if encoded.is_empty() => Value::Array(Vec::new()),
            WireDecoding::CommaList(item) => encoded
                .split(LIST_SEPARATOR)
                .map(|encoded_item| item.decode(&decode_text(encoded_item)))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_value_that_does_not_decode_stays_text() {
        let cases = [
            (ScalarDecoding::Text, "10", json!("10")),
            (ScalarDecoding::Number, "10", json!(10)),
            (ScalarDecoding::Number, "ten", json!("ten")),
            (ScalarDecoding::Number, "", json!("")),
            (ScalarDecoding::Number, "1e400", json!("1e400")),
            (ScalarDecoding::Boolean, "true", json!(true)),
            (ScalarDecoding::Boolean, "false", json!(false)),
            (ScalarDecoding::Boolean, "TRUE", json!("TRUE")),
        ];

        for (decoding, text, expected) in cases {
            assert_eq!(decoding.decode(text), expected, "{decoding:?} of {text:?}");
        }
    }
}
