//! A request body read as JSON, stricter than `serde_json` alone.

use std::fmt;

use serde::Deserializer;
use serde::de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};

use crate::json_number;

/// The deepest nesting read, `serde_json`'s own default: every later step recurses over the value, and the typed
/// readers of a wide recursive schema take some kilobytes of a worker's stack for each level.
const MAX_DEPTH: usize = 128;

/// The member under which `serde_json` hands a number over when its `arbitrary_precision` is on.
const NUMBER_TOKEN: &str = "$serde_json::private::Number";

/// A body that is not one JSON document. It says nothing more, since a parser's message quotes the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MalformedJson;

/// The value of a body: UTF-8 without a byte order mark, no member twice, no number past every double.
pub(crate) fn parse(body: &[u8]) -> Result<Value, MalformedJson> {
    let text = std::str::from_utf8(body).map_err(|_| MalformedJson)?;

    if nests_too_deep(text) {
        return Err(MalformedJson);
    }

    let mut deserializer = serde_json::Deserializer::from_str(text);
    // The scan above is the one limit: `serde_json`'s own would refuse the 128th level.
    deserializer.disable_recursion_limit();

    let value = StrictValue {
        number_form: NumberForm::in_this_build(),
    }
    .deserialize(&mut deserializer)
    .map_err(|_| MalformedJson)?;

    deserializer.end().map_err(|_| MalformedJson)?;

    Ok(value)
}

/// Counts brackets outside strings, without recursion. A malformed text is left to the parser.
fn nests_too_deep(text: &str) -> bool {
    let mut depth: usize = 0;
    let mut is_in_string = false;
    let mut is_escaped = false;

    for byte in text.bytes() {
        if is_escaped {
            is_escaped = false;
            continue;
        }

        match byte {
            b'\\' if is_in_string => is_escaped = true,
            b'"' => is_in_string = !is_in_string,
            b'[' | b'{' if !is_in_string => depth += 1,
            b']' | b'}' if !is_in_string => depth = depth.saturating_sub(1),
            _ => {}
        }

        if depth > MAX_DEPTH {
            return true;
        }
    }

    false
}

/// How `serde_json` hands a number to a visitor.
#[derive(Clone, Copy)]
enum NumberForm {
    Native,
    /// A one-member map holding the number's text.
    TokenMap,
}

impl NumberForm {
    /// The app chooses the features of `serde_json`, and `arbitrary_precision` changes the form.
    fn in_this_build() -> Self {
        // Only that feature reads a number past every double.
        if serde_json::from_str::<Number>("1e999").is_ok() {
            Self::TokenMap
        } else {
            Self::Native
        }
    }
}

#[derive(Clone, Copy)]
struct StrictValue {
    number_form: NumberForm,
}

impl<'de> DeserializeSeed<'de> for StrictValue {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StrictValue {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E: Error>(self, boolean: bool) -> Result<Value, E> {
        Ok(Value::Bool(boolean))
    }

    fn visit_i64<E: Error>(self, integer: i64) -> Result<Value, E> {
        Ok(Value::from(integer))
    }

    fn visit_u64<E: Error>(self, integer: u64) -> Result<Value, E> {
        Ok(Value::from(integer))
    }

    fn visit_f64<E: Error>(self, double: f64) -> Result<Value, E> {
        json_number::from_double(double).ok_or_else(|| E::custom("number out of range"))
    }

    fn visit_str<E: Error>(self, string: &str) -> Result<Value, E> {
        Ok(Value::from(string))
    }

    fn visit_string<E: Error>(self, string: String) -> Result<Value, E> {
        Ok(Value::from(string))
    }

    fn visit_seq<Items: SeqAccess<'de>>(self, mut items: Items) -> Result<Value, Items::Error> {
        let mut values = Vec::new();

        while let Some(value) = items.next_element_seed(self)? {
            values.push(value);
        }

        Ok(Value::Array(values))
    }

    fn visit_map<Members: MapAccess<'de>>(
        self,
        mut members: Members,
    ) -> Result<Value, Members::Error> {
        let mut object = Map::new();

        while let Some(name) = members.next_key::<String>()? {
            if matches!(self.number_form, NumberForm::TokenMap) && name == NUMBER_TOKEN {
                let text: String = members.next_value()?;

                return json_number::parse(&text)
                    .ok_or_else(|| Members::Error::custom("number out of range"));
            }

            let value = members.next_value_seed(self)?;

            if object.insert(name, value).is_some() {
                return Err(Members::Error::custom("duplicate member"));
            }
        }

        Ok(Value::Object(object))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::sample::{Index, select};
    use serde_json::json;

    fn nested_lists(depth: usize) -> String {
        format!("{}{}", "[".repeat(depth), "]".repeat(depth))
    }

    #[test]
    fn a_document_reads_as_its_value() {
        let cases = [
            ("null", json!(null)),
            (" [true, false]\n", json!([true, false])),
            (r#""\ud83d\ude00\n""#, json!("\u{1f600}\n")),
            (
                r#"{"b":{"a":1},"a":{"a":2}}"#,
                json!({"a": {"a": 2}, "b": {"a": 1}}),
            ),
            (
                "[1.0,1e2,-0,1.5,18446744073709551615]",
                json!([1, 100, 0, 1.5, u64::MAX]),
            ),
        ];

        for (body, expected) in cases {
            assert_eq!(parse(body.as_bytes()), Ok(expected), "body {body}");
        }
    }

    #[test]
    fn what_another_server_could_read_differently_is_malformed() {
        let bodies: [&[u8]; 14] = [
            b"",
            b" ",
            b"{",
            b"{} {}",
            b"[1,]",
            b"NaN",
            b"'a'",
            b"1e400",
            b"\xef\xbb\xbf{}",
            b"\"\xff\"",
            br#""\ud800""#,
            br#"{"\udc00":1}"#,
            br#"{"a":1,"a":1}"#,
            br#"[{"a":1,"b":2,"\u0061":3}]"#,
        ];

        for body in bodies {
            let shown = String::from_utf8_lossy(body);

            assert_eq!(parse(body), Err(MalformedJson), "body {shown}");
        }
    }

    #[test]
    fn nesting_is_read_to_the_limit_and_refused_past_it() {
        assert!(parse(nested_lists(MAX_DEPTH).as_bytes()).is_ok());
        assert!(parse(nested_lists(MAX_DEPTH + 1).as_bytes()).is_err());
        assert!(parse("[".repeat(1_000_000).as_bytes()).is_err());
    }

    #[test]
    fn brackets_inside_strings_do_not_nest() {
        let body = format!(r#"["\"{}"]"#, "[{".repeat(MAX_DEPTH));

        assert!(parse(body.as_bytes()).is_ok());
    }

    /// The value with each number in the form the decoder gives it.
    fn with_decoded_numbers(value: Value) -> Value {
        match value {
            Value::Number(number) => json_number::parse(&number.to_string()).unwrap(),
            Value::Array(items) => items.into_iter().map(with_decoded_numbers).collect(),
            Value::Object(members) => members
                .into_iter()
                .map(|(name, member)| (name, with_decoded_numbers(member)))
                .collect(),
            other => other,
        }
    }

    fn member_count(value: &Value) -> usize {
        match value {
            Value::Array(items) => items.iter().map(member_count).sum(),
            Value::Object(members) => {
                members.len() + members.values().map(member_count).sum::<usize>()
            }
            _ => 0,
        }
    }

    fn json_value() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            any::<i64>().prop_map(Value::from),
            any::<u64>().prop_map(Value::from),
            any::<f64>().prop_map(Value::from),
            any::<String>().prop_map(Value::from),
        ];

        leaf.prop_recursive(6, 64, 8, |inner| {
            prop_oneof![
                vec(inner.clone(), 0..8).prop_map(Value::Array),
                vec((any::<String>(), inner), 0..8)
                    .prop_map(|members| members.into_iter().collect()),
            ]
        })
    }

    /// Text close to JSON. No token opens a string alone, so every colon is a member's.
    fn near_json() -> impl Strategy<Value = String> {
        const TOKENS: &[&str] = &[
            "{",
            "}",
            "[",
            "]",
            ",",
            ":",
            " ",
            "null",
            "true",
            "1",
            "-0",
            "1.0",
            "2.5e3",
            "01",
            r#""a""#,
            r#""b""#,
            r#""\u0061""#,
            r#""\ud800""#,
            r#""a":1"#,
            r#""b":[]"#,
            "\"",
            "\\",
        ];

        vec(select(TOKENS), 0..12).prop_map(|tokens| tokens.concat())
    }

    proptest! {
        #[test]
        fn a_document_with_a_changed_byte_is_read_or_refused(
            document in json_value(),
            position in any::<Index>(),
            byte in prop_oneof![any::<u8>(), select(b"0123456789 ,:.-eE[]{}\"\\".as_slice())],
        ) {
            let mut body = serde_json::to_vec(&document).unwrap();
            *position.get_mut(&mut body) = byte;

            if let Ok(value) = parse(&body) {
                let reference: Value = serde_json::from_slice(&body).unwrap();

                prop_assert_eq!(value, with_decoded_numbers(reference));
            }
        }

        #[test]
        fn a_written_document_reads_back(value in json_value()) {
            let body = serde_json::to_vec(&value).unwrap();

            prop_assert_eq!(parse(&body), Ok(with_decoded_numbers(value)));
        }

        #[test]
        fn only_a_member_sent_twice_parts_the_decoder_from_serde_json(
            members in vec(near_json(), 1..4),
        ) {
            let text = members.join(",");

            for body in [text.clone(), format!("{{{text}}}"), format!("[{text}]")] {
                let reference = serde_json::from_str::<Value>(&body).ok();
                let is_duplicated = reference
                    .as_ref()
                    .is_some_and(|value| member_count(value) != body.matches(':').count());
                let expected = reference.filter(|_| !is_duplicated).map(with_decoded_numbers);

                prop_assert_eq!(parse(body.as_bytes()).ok(), expected, "body {}", body);
            }
        }
    }
}
