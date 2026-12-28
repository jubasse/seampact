//! JSON text as `JSON.stringify` writes it with object members sorted, the text every digest reads.

use std::cmp::Ordering;

use serde_json::{Map, Value};

/// What a digest reads, borrowed: a request's body may be large.
pub(crate) enum CanonicalInput<'request> {
    /// One value.
    Value(&'request Value),
    /// An object by its members.
    Object(&'request Map<String, Value>),
    /// An object put together from members that live apart.
    Members(Vec<(&'request str, CanonicalInput<'request>)>),
}

impl<'request> From<&'request Value> for CanonicalInput<'request> {
    fn from(value: &'request Value) -> Self {
        Self::Value(value)
    }
}

/// The canonical text of a list of values.
///
/// Recurses once per nesting level of the values: the body decoder bounds a request's.
pub(crate) fn canonical_list<'request>(
    inputs: impl IntoIterator<Item = impl Into<CanonicalInput<'request>>>,
) -> String {
    let mut text = String::new();
    push_list(&mut text, inputs.into_iter().map(Into::into), push_input);

    text
}

/// The canonical text of one value.
pub(crate) fn canonical_value(value: &Value) -> String {
    let mut text = String::new();
    push_value(&mut text, value);

    text
}

fn push_input(text: &mut String, input: CanonicalInput<'_>) {
    match input {
        CanonicalInput::Value(value) => push_value(text, value),
        CanonicalInput::Object(members) => push_object(text, members),
        CanonicalInput::Members(members) => push_members(text, members, push_input),
    }
}

fn push_value(text: &mut String, value: &Value) {
    match value {
        Value::Null => text.push_str("null"),
        Value::Bool(true) => text.push_str("true"),
        Value::Bool(false) => text.push_str("false"),
        // Only serde_json's `arbitrary_precision` holds a number past every double: `null` in JavaScript.
        Value::Number(number) => match number.as_f64() {
            Some(double) => text.push_str(&number_text(double)),
            None => text.push_str("null"),
        },
        Value::String(string) => push_string(text, string),
        Value::Array(items) => push_list(text, items, push_value),
        Value::Object(members) => push_object(text, members),
    }
}

fn push_list<Item>(
    text: &mut String,
    items: impl IntoIterator<Item = Item>,
    push_item: impl Fn(&mut String, Item),
) {
    text.push('[');

    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            text.push(',');
        }

        push_item(text, item);
    }

    text.push(']');
}

fn push_object(text: &mut String, members: &Map<String, Value>) {
    let members = members
        .iter()
        .map(|(name, value)| (name.as_str(), value))
        .collect();

    push_members(text, members, push_value);
}

fn push_members<Member>(
    text: &mut String,
    mut members: Vec<(&str, Member)>,
    push_member: impl Fn(&mut String, Member),
) {
    members.sort_unstable_by(|(left, _), (right, _)| compare_names(left, right));

    text.push('{');

    for (index, (name, value)) in members.into_iter().enumerate() {
        if index > 0 {
            text.push(',');
        }

        push_string(text, name);
        text.push(':');
        push_member(text, value);
    }

    text.push('}');
}

/// Array-index names first in numeric order, as a JavaScript object keeps its own keys, then the
/// others by UTF-16 code unit, as JavaScript sorts text.
fn compare_names(left: &str, right: &str) -> Ordering {
    match (array_index(left), array_index(right)) {
        (Some(left_index), Some(right_index)) => left_index.cmp(&right_index),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.encode_utf16().cmp(right.encode_utf16()),
    }
}

/// The array index a member name spells: a canonical integer below 2^32 - 1.
fn array_index(name: &str) -> Option<u32> {
    let is_canonical =
        name == "0" || (!name.starts_with('0') && name.bytes().all(|byte| byte.is_ascii_digit()));

    if !is_canonical {
        return None;
    }

    name.parse().ok().filter(|index| *index != u32::MAX)
}

fn push_string(text: &mut String, string: &str) {
    text.push('"');

    for character in string.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\u{8}' => text.push_str("\\b"),
            '\u{c}' => text.push_str("\\f"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            '\0'..='\u{1f}' => {
                let escape = format!("\\u{:04x}", u32::from(character));
                text.push_str(&escape);
            }
            _ => text.push(character),
        }
    }

    text.push('"');
}

/// A finite number as ECMAScript's `Number::toString` writes it.
///
/// Not from `std`, which takes the upper one of two shortest texts equally close to the number.
pub(crate) fn number_text(number: f64) -> String {
    ryu_js::Buffer::new().format_finite(number).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn numbers_change_form_at_the_ecmascript_thresholds() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (0.1, "0.1"),
            (-2.5, "-2.5"),
            (0.000_001, "0.000001"),
            (0.000_000_9, "9e-7"),
            (1e20, "100000000000000000000"),
            (999_999_999_999_999_900_000.0, "999999999999999900000"),
            (1e21, "1e+21"),
            (9_007_199_254_740_993.0, "9007199254740992"),
            (5e-324, "5e-324"),
            (f64::MIN, "-1.7976931348623157e+308"),
        ];

        for (number, expected) in cases {
            assert_eq!(number_text(number), expected, "number {number:e}");
        }
    }

    /// `-1172481875877679.25` sits halfway between two shortest texts: ECMAScript takes the even digit.
    #[test]
    fn a_tie_between_two_shortest_texts_goes_to_the_even_digit() {
        let number = f64::from_bits(14_055_920_764_899_458_237);

        assert_eq!(number_text(number), "-1172481875877679.2");
    }

    #[test]
    fn only_canonical_integers_below_the_largest_u32_sort_as_indexes() {
        let object = json!({"b": 1, "": 2, "00": 3, "+1": 4, "4294967295": 5, "4294967294": 6, "0": 7, "10": 8, "9": 9});

        assert_eq!(
            canonical_list([&object]),
            r#"[{"0":7,"9":9,"10":8,"4294967294":6,"":2,"+1":4,"00":3,"4294967295":5,"b":1}]"#
        );
    }

    /// The binary exponents and fraction places whose every number is halfway between two shortest
    /// texts: its exact decimal text ends in 25 or 75, and one digit less still reads back as it.
    const TIE_RANGES: [(u32, u32); 4] = [(43, 4), (46, 3), (49, 2), (50, 2)];

    proptest! {
        #[test]
        fn every_tie_goes_to_the_even_digit(
            (exponent, places) in prop::sample::select(TIE_RANGES.to_vec()),
            random_bits in any::<u64>(),
            is_negative in any::<bool>(),
        ) {
            // The last of the fraction places is set and every finer one cleared.
            let last_place = f64::MANTISSA_DIGITS - 1 - exponent - places;
            let mantissa = (((random_bits >> 12) >> last_place) | 1) << last_place;
            let sign = u64::from(is_negative) << 63;
            let number = f64::from_bits(sign | (u64::from(1023 + exponent) << 52) | mantissa);

            let exact = format!("{number:.*}", usize::try_from(places).unwrap());
            let below = exact.strip_suffix('5').unwrap();
            let even = match below.strip_suffix('7') {
                Some(head) => format!("{head}8"),
                None => below.to_owned(),
            };

            prop_assert_eq!(number_text(number), even, "exact {}", exact);
        }

        #[test]
        fn strings_escape_as_serde_json_escapes_them(string in any::<String>()) {
            let mut text = String::new();
            push_string(&mut text, &string);

            prop_assert_eq!(text, serde_json::to_string(&string).unwrap());
        }
    }
}
