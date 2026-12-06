//! The exact integer step of a decimal `multipleOf`.

use num_bigint::BigUint;
use seampact_diagnostics::InternalError;
use seampact_target::TargetFailure;

/// The largest power of ten, as a digit count, the step is scaled by: past it the TypeScript's
/// `BigInt` throws too, long before the power fits memory.
const MAX_STEP_SCALE: u32 = 1_000_000;

/// The pieces of a decimal literal: the digits before and after the point, and the exponent.
pub(crate) struct DecimalParts<'literal> {
    pub(crate) whole_digits: &'literal str,
    pub(crate) fraction_digits: &'literal str,
    pub(crate) exponent_text: Option<&'literal str>,
}

/// An integer is a multiple of `p / 10^d` exactly when it is a multiple of `p / gcd(p, 10^d)`:
/// the exact integer step of a decimal `multipleOf` step, which a validator checks with an
/// integer remainder. `None` for a literal that is not a nonzero decimal.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an exponent so large that the step has no representation.
pub(super) fn reduced_integer_step(literal: &str) -> Result<Option<String>, TargetFailure> {
    let Some(parts) = decimal_parts(literal) else {
        return Ok(None);
    };
    let written = format!("{}{}", parts.whole_digits, parts.fraction_digits);

    if written.is_empty() {
        return Ok(None);
    }

    let Ok(digits) = written.parse::<BigUint>() else {
        return Ok(None);
    };

    if digits == BigUint::from(0_u32) {
        return Ok(None);
    }

    let scale = fraction_scale(&parts, literal)?;

    if scale <= 0 {
        let factor = ten_to_the(scale.unsigned_abs())?;

        return Ok(Some((digits * factor).to_string()));
    }

    let divisor = greatest_common_divisor(digits.clone(), ten_to_the(scale.unsigned_abs())?);

    Ok(Some((digits / divisor).to_string()))
}

fn greatest_common_divisor(first: BigUint, second: BigUint) -> BigUint {
    let mut larger = first;
    let mut smaller = second;

    while smaller != BigUint::from(0_u32) {
        let remainder = &larger % &smaller;

        larger = smaller;
        smaller = remainder;
    }

    larger
}

/// The number of fraction digits less the exponent: the power of ten the digits are divided by.
fn fraction_scale(parts: &DecimalParts<'_>, literal: &str) -> Result<i64, TargetFailure> {
    let exponent = match parts.exponent_text {
        None => 0,
        Some(text) => text.parse::<i64>().map_err(|_| too_large(literal))?,
    };
    let fraction_length =
        i64::try_from(parts.fraction_digits.len()).map_err(|_| too_large(literal))?;

    fraction_length
        .checked_sub(exponent)
        .ok_or_else(|| too_large(literal))
}

fn ten_to_the(power: u64) -> Result<BigUint, TargetFailure> {
    let bounded = u32::try_from(power)
        .ok()
        .filter(|bounded| *bounded <= MAX_STEP_SCALE)
        .ok_or_else(|| {
            InternalError::new(format!(
                "the multipleOf step needs 10 to the power {power}, past the {MAX_STEP_SCALE} the plan holds"
            ))
        })?;

    Ok(BigUint::from(10_u32).pow(bounded))
}

fn too_large(literal: &str) -> TargetFailure {
    InternalError::new(format!(
        "the exponent of the multipleOf step '{literal}' is out of range"
    ))
    .into()
}

/// `/^(\d*)\.?(\d*)(?:[eE]([+-]?\d+))?$/`: ASCII digits only, no sign on the mantissa.
pub(crate) fn decimal_parts(literal: &str) -> Option<DecimalParts<'_>> {
    let (whole_digits, after_whole) = split_digits(literal);
    let after_point = after_whole.strip_prefix('.').unwrap_or(after_whole);
    let (fraction_digits, tail) = split_digits(after_point);

    if tail.is_empty() {
        return Some(DecimalParts {
            whole_digits,
            fraction_digits,
            exponent_text: None,
        });
    }

    let exponent_text = tail.strip_prefix(['e', 'E'])?;
    let exponent_digits = exponent_text
        .strip_prefix(['+', '-'])
        .unwrap_or(exponent_text);

    if exponent_digits.is_empty() || !exponent_digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    Some(DecimalParts {
        whole_digits,
        fraction_digits,
        exponent_text: Some(exponent_text),
    })
}

fn split_digits(text: &str) -> (&str, &str) {
    let digit_length = text.bytes().take_while(u8::is_ascii_digit).count();

    text.split_at(digit_length)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(literal: &str) -> Option<String> {
        reduced_integer_step(literal).unwrap()
    }

    #[test]
    fn reduces_a_decimal_step_to_its_integer_step() {
        assert_eq!(step("0.5").as_deref(), Some("1"));
        assert_eq!(step("2.5").as_deref(), Some("5"));
        assert_eq!(step("150").as_deref(), Some("150"));
        assert_eq!(step("1.50e1").as_deref(), Some("15"));
        assert_eq!(step("0.25").as_deref(), Some("1"));
    }

    #[test]
    fn scales_a_step_by_a_positive_exponent() {
        assert_eq!(step("5e2").as_deref(), Some("500"));
        assert_eq!(step("1E+3").as_deref(), Some("1000"));
        assert_eq!(step("5e-1").as_deref(), Some("1"));
    }

    #[test]
    fn keeps_every_digit_of_a_step_past_a_double() {
        assert_eq!(
            step("12345678901234567890123").as_deref(),
            Some("12345678901234567890123")
        );
    }

    #[test]
    fn a_zero_or_non_decimal_step_has_none() {
        for literal in [
            "", "0", "0.0", "0e5", ".", "-1", "+1", "1e", "1.2.3", "0x10", "١",
        ] {
            assert_eq!(step(literal), None, "{literal}");
        }
    }

    #[test]
    fn a_step_with_an_absurd_exponent_is_an_internal_failure() {
        assert!(reduced_integer_step("1e9999999999999999999999").is_err());
        assert!(reduced_integer_step("1e2000000").is_err());
        assert!(reduced_integer_step("1e-2000000").is_err());
    }
}
