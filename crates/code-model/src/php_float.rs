//! A float as PHP's `var_export` writes it (`serialize_precision` -1): the shortest digits that
//! read back, with a fraction always, and an exponent past the ranges `php_gcvt` keeps plain.

/// The most digits before the decimal point `php_gcvt` writes in plain notation.
const PLAIN_INTEGER_DIGITS: i32 = 17;

/// The decimal exponent below which `php_gcvt` switches to the exponent notation.
const PLAIN_SMALLEST_POINT: i32 = -3;

/// The text of `value`: `1.0`, `0.5`, `1.0E+25`, `1.5E-5`, `-0.0`.
#[must_use]
pub(crate) fn php_float_text(value: f64) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let (digits, point) = shortest_digits(value.abs());

    // `point` is where the decimal point sits relative to the digits: `0.d1d2...` times 10^point.
    let exponent_notation = if point < 0 {
        point < PLAIN_SMALLEST_POINT
    } else {
        point > PLAIN_INTEGER_DIGITS
    };

    if exponent_notation {
        let exponent = point - 1;
        let fraction = digits
            .get(1..)
            .filter(|rest| !rest.is_empty())
            .unwrap_or("0");
        let first = digits.get(..1).unwrap_or("0");
        let exponent_sign = if exponent < 0 { "-" } else { "+" };

        return format!("{sign}{first}.{fraction}E{exponent_sign}{}", exponent.abs());
    }

    format!("{sign}{}", plain_notation(&digits, point))
}

fn plain_notation(digits: &str, point: i32) -> String {
    let digit_count = i32::try_from(digits.len()).unwrap_or(i32::MAX);

    if point <= 0 {
        let zeros = "0".repeat(usize::try_from(-point).unwrap_or(0));

        return format!("0.{zeros}{digits}");
    }

    if digit_count <= point {
        let zeros = "0".repeat(usize::try_from(point - digit_count).unwrap_or(0));

        return format!("{digits}{zeros}.0");
    }

    let split = usize::try_from(point).unwrap_or(0);

    format!(
        "{}.{}",
        digits.get(..split).unwrap_or(""),
        digits.get(split..).unwrap_or("")
    )
}

/// The shortest digits of `value` (non-negative) and the position of the decimal point; zero
/// has the digit `0` and the point `1`.
fn shortest_digits(value: f64) -> (String, i32) {
    if value == 0.0 {
        return ("0".to_owned(), 1);
    }

    let scientific = format!("{value:e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i32 = exponent.parse().unwrap_or(0);

    (digits, exponent + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each text is what PHP 8.5 `var_export` gives the float.
    #[test]
    fn a_float_is_written_as_php_exports_it() {
        let cases = [
            (1.0, "1.0"),
            (0.5, "0.5"),
            (1e14, "100000000000000.0"),
            (1e15, "1000000000000000.0"),
            (1e17, "1.0E+17"),
            (1e18, "1.0E+18"),
            (1.5e-5, "1.5E-5"),
            (0.0001, "0.0001"),
            (1e-5, "1.0E-5"),
            (123_456_789_012_345_678.0, "1.2345678901234568E+17"),
            (-0.0, "-0.0"),
            (1e22, "1.0E+22"),
            (-2.25, "-2.25"),
        ];

        for (value, text) in cases {
            assert_eq!(php_float_text(value), text, "{value:?}");
        }
    }
}
