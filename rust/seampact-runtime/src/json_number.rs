//! Numbers as the decoded request holds them: an integer whenever the value is one.

use serde::de::IgnoredAny;
use serde_json::{Number, Value};

/// The value of a JSON number text; none when the text is not one, or is past every double.
pub(crate) fn parse(text: &str) -> Option<Value> {
    if !is_json_number(text) {
        return None;
    }

    if let Ok(integer) = text.parse::<i64>() {
        return Some(Value::from(integer));
    }

    if let Ok(integer) = text.parse::<u64>() {
        return Some(Value::from(integer));
    }

    from_double(text.parse().ok()?)
}

/// The value of a double; none when it is infinite or not a number.
///
/// `1.0` and `1e2` are integers in JSON Schema, and serde refuses a double for an `i64` member.
pub(crate) fn from_double(double: f64) -> Option<Value> {
    let integer = if double.fract() == 0.0 {
        // `{:.0}` writes every digit, where `{}` rounds past 2^53.
        format!("{double:.0}").parse::<i64>().ok()
    } else {
        None
    };

    integer
        .map(Value::from)
        .or_else(|| Number::from_f64(double).map(Value::Number))
}

fn is_json_number(text: &str) -> bool {
    // serde_json also takes the whitespace around a document, and documents that are not numbers.
    let starts_as_number = text.starts_with(|first: char| first == '-' || first.is_ascii_digit());
    let ends_as_number = text.ends_with(|last: char| last.is_ascii_digit());

    starts_as_number && ends_as_number && serde_json::from_str::<IgnoredAny>(text).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_integral_number_is_an_integer_however_it_is_written() {
        let cases = [
            ("0", json!(0)),
            ("-0", json!(0)),
            ("-0.0", json!(0)),
            ("1.0", json!(1)),
            ("1e2", json!(100)),
            ("-2.50E1", json!(-25)),
            ("1.5", json!(1.5)),
            ("9007199254740993", json!(9_007_199_254_740_993_i64)),
            ("9223372036854775807", json!(i64::MAX)),
            ("9223372036854775808", json!(9_223_372_036_854_775_808_u64)),
            ("-9223372036854775808", json!(i64::MIN)),
            ("-9.223372036854775808e18", json!(i64::MIN)),
            ("18446744073709551616", json!(18_446_744_073_709_551_616.0)),
            ("1e-400", json!(0)),
        ];

        for (text, expected) in cases {
            assert_eq!(parse(text), Some(expected), "number {text}");
        }
    }

    #[test]
    fn a_text_json_does_not_read_as_a_number_is_refused() {
        let texts = [
            "", "-", "+1", "01", "1.", ".5", "1e", " 1", "1 ", "1,2", "0x10", "NaN", "Infinity",
            "1_000", "[1]", "\u{661}", "1e400", "-1e400",
        ];

        for text in texts {
            assert_eq!(parse(text), None, "text {text:?}");
        }
    }
}
