//! JSON equality as `isDeepStrictEqual` reads it.

use seampact_json::JsonValue;

/// Members compare in any order; `-0` is not `0`, unlike `JsonValue`'s own equality.
pub(crate) fn is_deep_strict_equal(left: &JsonValue, right: &JsonValue) -> bool {
    match (left, right) {
        (JsonValue::Number(left), JsonValue::Number(right)) => {
            left.to_f64().to_bits() == right.to_f64().to_bits()
        }
        (JsonValue::Array(left), JsonValue::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| is_deep_strict_equal(left, right))
        }
        (JsonValue::Object(left), JsonValue::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(name, value)| {
                    right
                        .get(name)
                        .is_some_and(|other| is_deep_strict_equal(value, other))
                })
        }
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_zero_differs_and_member_order_does_not() {
        let cases = [
            ("0", "-0", false),
            ("-0", "-0.0", true),
            ("1", "1.0", true),
            (r#"{"a":1,"b":[2]}"#, r#"{"b":[2],"a":1}"#, true),
            (r#"{"a":1}"#, r#"{"a":1,"b":null}"#, false),
            ("[0]", "[-0]", false),
        ];

        for (left, right, expected) in cases {
            let equal = is_deep_strict_equal(
                &serde_json::from_str(left).unwrap(),
                &serde_json::from_str(right).unwrap(),
            );

            assert_eq!(equal, expected, "input {left} and {right}");
        }
    }
}
