//! JSON text as `JSON.stringify` writes it with object members sorted, the text every digest reads.

use std::cmp::Ordering;

use serde_json::{Map, Value};

/// ECMAScript writes a number in plain digits while its decimal point sits at most this far right.
const PLAIN_POINT_MAX: i32 = 21;

/// And at least this far left: `0.000001` is plain, `1e-7` is not.
const PLAIN_POINT_MIN: i32 = -5;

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
fn number_text(number: f64) -> String {
    if number == 0.0 {
        return "0".to_owned();
    }

    // Rust's exponent form holds the same shortest digits as ECMAScript's, always as `<digits>e<exponent>`.
    let scientific = format!("{number:e}");
    let (sign, magnitude) = match scientific.strip_prefix('-') {
        Some(magnitude) => ("-", magnitude),
        None => ("", scientific.as_str()),
    };
    let (mantissa, exponent_text) = magnitude.split_once('e').unwrap_or((magnitude, "0"));
    let exponent = exponent_text.parse().unwrap_or(0);

    format!("{sign}{}", magnitude_text(mantissa, exponent))
}

fn magnitude_text(mantissa: &str, exponent: i32) -> String {
    let point = exponent + 1;

    if !(PLAIN_POINT_MIN..=PLAIN_POINT_MAX).contains(&point) {
        return format!("{mantissa}e{exponent:+}");
    }

    let digits = mantissa.replace('.', "");
    let shift = usize::try_from(point.unsigned_abs()).unwrap_or(0);

    if point <= 0 {
        return format!("0.{}{digits}", "0".repeat(shift));
    }

    match digits.split_at_checked(shift) {
        Some((integral, "")) => integral.to_owned(),
        Some((integral, fraction)) => format!("{integral}.{fraction}"),
        None => format!("{digits:0<shift$}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    /// The number text of the `ryu-js` crate, an ECMAScript implementation's own.
    fn ecmascript_text(number: f64) -> String {
        ryu_js::Buffer::new().format_finite(number).to_owned()
    }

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

    #[test]
    fn only_canonical_integers_below_the_largest_u32_sort_as_indexes() {
        let object = json!({"b": 1, "": 2, "00": 3, "+1": 4, "4294967295": 5, "4294967294": 6, "0": 7, "10": 8, "9": 9});

        assert_eq!(
            canonical_list([&object]),
            r#"[{"0":7,"9":9,"10":8,"4294967294":6,"":2,"+1":4,"00":3,"4294967295":5,"b":1}]"#
        );
    }

    proptest! {
        #[test]
        fn numbers_read_as_the_ecmascript_reference_writes_them(bits in any::<u64>()) {
            let number = f64::from_bits(bits);
            prop_assume!(number.is_finite());

            prop_assert_eq!(number_text(number), ecmascript_text(number));
        }

        #[test]
        fn everyday_numbers_read_as_the_ecmascript_reference_writes_them(
            digits in -1_000_000_000_i32..1_000_000_000,
            scale in -12_i32..25,
        ) {
            let number = f64::from(digits) * 10_f64.powi(scale);

            prop_assert_eq!(number_text(number), ecmascript_text(number));
        }

        #[test]
        fn strings_escape_as_serde_json_escapes_them(string in any::<String>()) {
            let mut text = String::new();
            push_string(&mut text, &string);

            prop_assert_eq!(text, serde_json::to_string(&string).unwrap());
        }
    }
}
