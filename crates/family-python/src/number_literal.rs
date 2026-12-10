//! A decimal literal of the IR as the Python number a Pydantic constraint is written with.

use seampact_code_model::python_float_text;
use seampact_diagnostics::InternalError;
use seampact_ir::ScalarType;

/// The Python text of the decimal `literal` bounding a value of type `scalar`: an integer
/// scalar's whole number as an integer of any size, any other as Python's `repr` of the float.
///
/// # Errors
///
/// [`InternalError`] for a literal that is not a decimal number.
pub(crate) fn number_literal(literal: &str, scalar: &ScalarType) -> Result<String, InternalError> {
    if matches!(scalar, ScalarType::Integer)
        && let Some(whole) = whole_number_text(literal)
    {
        return Ok(whole);
    }

    let value: f64 = literal.parse().map_err(|_| {
        InternalError::new(format!("the decimal literal '{literal}' is not a number"))
    })?;

    Ok(python_float_text(value))
}

// A literal `-?digits(.digits)?` whose fraction is all zeros, as Python's `str(int(Decimal))`.
fn whole_number_text(literal: &str) -> Option<String> {
    let (sign, unsigned) = literal
        .strip_prefix('-')
        .map_or(("", literal), |rest| ("-", rest));
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));

    if !fraction.chars().all(|digit| digit == '0') {
        return None;
    }

    if whole.chars().all(|digit| digit == '0') {
        return Some("0".to_owned());
    }

    Some(format!("{sign}{whole}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each expected text is what `repr(float(Decimal(literal)))` or `str(int(Decimal(literal)))` prints.
    #[test]
    fn a_literal_is_written_as_python_writes_the_number() {
        let cases = [
            ("10", ScalarType::Integer, "10"),
            ("-0.0", ScalarType::Integer, "0"),
            ("9007199254740993", ScalarType::Integer, "9007199254740993"),
            ("1.5", ScalarType::Integer, "1.5"),
            ("10", ScalarType::Number, "10.0"),
            ("0.5", ScalarType::Number, "0.5"),
            ("12.50", ScalarType::Number, "12.5"),
            ("0.0001", ScalarType::Number, "0.0001"),
            ("0.00001", ScalarType::Number, "1e-05"),
            ("10000000000000000", ScalarType::Number, "1e+16"),
            ("-3", ScalarType::String, "-3.0"),
        ];

        for (literal, scalar, expected) in cases {
            assert_eq!(
                number_literal(literal, &scalar).ok().as_deref(),
                Some(expected),
                "literal {literal} of {scalar:?}"
            );
        }
    }
}
