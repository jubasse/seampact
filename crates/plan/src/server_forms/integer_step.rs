//! The exact integer step of a `multipleOf` on an integer, as a 64-bit integer
//! (`IntegerStep.php`).
//!
//! An integer is a multiple of `p / 10^d` exactly when it is a multiple of `p / gcd(p, 10^d)`,
//! so `2.5` gives 5 and `0.07` gives 7. A step beyond the 64-bit range waits.

use seampact_diagnostics::InternalError;
use seampact_ir::{ScalarType, ScalarTypeUse};
use seampact_target::{IrLocation, TargetFailure};

use crate::refusal_code::MULTIPLE_OF_INVALID;
use crate::server_forms::{Delivery, Refusals};
use crate::validators::integer_step::{DecimalParts, decimal_parts};

/// The form of the refusal of a step beyond the 64-bit range.
const MULTIPLE_OF_WIDE_FORM: &str = "multipleOf.wide";

/// Up to 18 digits always fit a 64-bit integer.
const MAX_INT_DIGITS: usize = 18;

/// The prime factors of 10: the only ones `gcd(p, 10^d)` can hold.
const FACTORS_OF_TEN: [i64; 2] = [2, 5];

/// The exact integer step of a member's `multipleOf`, `None` when it has none or it is refused
/// at `at`: a `multipleOf` stays on `integer` and decimal and is refused on `number`, and a step
/// beyond the 64-bit range waits.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the literal passes the nonzero decimal check and still
/// does not reduce.
pub fn integer_step_of_member(
    type_use: &ScalarTypeUse,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<Option<i64>, TargetFailure> {
    let Some(literal) = &type_use.refinements.multiple_of else {
        return Ok(None);
    };
    let literal = literal.as_str();

    if type_use.r#type != ScalarType::Integer || !is_nonzero_decimal(literal) {
        refusals.inconsistent(
            MULTIPLE_OF_INVALID,
            &format!(
                "A 'multipleOf' of {literal} on a '{}' value, where ADR 0003 keeps a nonzero step on `integer` and decimal only",
                type_use.r#type.as_str()
            ),
            at,
        );

        return Ok(None);
    }

    let step = integer_step_of(literal)?;

    if step.is_none() {
        refusals.waiting(
            MULTIPLE_OF_WIDE_FORM,
            &format!("The integer step {literal}, beyond the PHP `int` range,"),
            at,
            Delivery::AfterOneZero,
        );
    }

    Ok(step)
}

/// Whether `literal` is a decimal literal with a nonzero mantissa.
#[must_use]
pub fn is_nonzero_decimal(literal: &str) -> bool {
    mantissa_digits_of(literal).is_some_and(|digits| !digits.trim_matches('0').is_empty())
}

/// The reduced step of the nonzero decimal `literal`, or `None` when it is beyond the 64-bit
/// range.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `literal` is not a nonzero decimal literal.
pub fn integer_step_of(literal: &str) -> Result<Option<i64>, TargetFailure> {
    let Some((parts, mantissa)) = split_decimal(literal) else {
        return Err(not_a_nonzero_decimal(literal));
    };
    let digits = mantissa.trim_start_matches('0');

    if digits.is_empty() {
        return Err(not_a_nonzero_decimal(literal));
    }

    let exponent = parts.exponent_text.map_or(0, saturating_exponent);
    let fraction_length = i64::try_from(parts.fraction_digits.len()).unwrap_or(i64::MAX);
    let scale = fraction_length.saturating_sub(exponent);

    if scale <= 0 {
        return Ok(whole_step(digits, scale.unsigned_abs()));
    }

    Ok(fractional_step(digits, scale))
}

// The digits with the zeros the exponent adds, when they fit.
fn whole_step(digits: &str, trailing_zeros: u64) -> Option<i64> {
    let digit_count = u64::try_from(digits.len()).ok()?;
    let written_count = digit_count.checked_add(trailing_zeros)?;

    if written_count > u64::try_from(MAX_INT_DIGITS).ok()? {
        return None;
    }

    (0..trailing_zeros).try_fold(digits_value(digits)?, |value, _| value.checked_mul(10))
}

fn fractional_step(digits: &str, scale: i64) -> Option<i64> {
    let mut digits = digits;
    let mut scale = scale;

    while scale > 0 {
        let Some(shorter) = digits.strip_suffix('0') else {
            break;
        };

        digits = shorter;
        scale -= 1;
    }

    if digits.len() > MAX_INT_DIGITS {
        return None;
    }

    let numerator = digits_value(digits)?;

    Some(FACTORS_OF_TEN.iter().fold(numerator, |value, factor| {
        without_factor(value, *factor, scale)
    }))
}

// Divides out `factor` at most `times` times, the share of 10^scale the numerator holds.
fn without_factor(value: i64, factor: i64, times: i64) -> i64 {
    let mut value = value;
    let mut divided = 0;

    while divided < times && value % factor == 0 {
        value /= factor;
        divided += 1;
    }

    value
}

fn digits_value(digits: &str) -> Option<i64> {
    digits.bytes().try_fold(0_i64, |value, digit| {
        value.checked_mul(10)?.checked_add(i64::from(digit - b'0'))
    })
}

// A leading `-` is part of the 1.x literal pattern.
fn split_decimal(literal: &str) -> Option<(DecimalParts<'_>, String)> {
    let parts = decimal_parts(literal.strip_prefix('-').unwrap_or(literal))?;
    let mantissa = format!("{}{}", parts.whole_digits, parts.fraction_digits);

    Some((parts, mantissa))
}

fn mantissa_digits_of(literal: &str) -> Option<String> {
    split_decimal(literal).map(|(_, mantissa)| mantissa)
}

// The exponent's digits can exceed the 64-bit range, which saturates as the PHP integer cast does.
fn saturating_exponent(text: &str) -> i64 {
    text.parse::<i64>().unwrap_or(if text.starts_with('-') {
        i64::MIN
    } else {
        i64::MAX
    })
}

fn not_a_nonzero_decimal(literal: &str) -> TargetFailure {
    InternalError::new(format!(
        "the step '{literal}' is not a nonzero decimal literal"
    ))
    .into()
}

#[cfg(test)]
mod tests {
    use seampact_target::TargetId;
    use seampact_target_testing::TestResult;
    use serde_json::json;

    use super::*;

    const TARGET: TargetId = TargetId::new("symfony");

    fn step(literal: &str) -> TestResult<Option<i64>> {
        Ok(integer_step_of(literal)?)
    }

    #[test]
    fn a_decimal_step_reduces_to_its_exact_integer_step() -> TestResult {
        for (literal, expected) in [
            ("3", 3),
            ("2.5", 5),
            ("0.07", 7),
            ("0.5", 1),
            ("1.50", 3),
            ("1e2", 100),
            ("0.1", 1),
        ] {
            assert_eq!(step(literal)?, Some(expected), "literal {literal}");
        }

        Ok(())
    }

    #[test]
    fn a_step_beyond_the_int_range_is_none() -> TestResult {
        assert_eq!(step("100000000000000000000")?, None);
        assert_eq!(step("1e19")?, None);
        assert_eq!(step("123456789012345678")?, Some(123_456_789_012_345_678));

        Ok(())
    }

    #[test]
    fn a_literal_that_is_no_nonzero_decimal_is_an_internal_failure() {
        assert!(integer_step_of("0.00").is_err());
        assert!(integer_step_of("two").is_err());
    }

    #[test]
    fn only_a_nonzero_decimal_is_a_step() {
        assert!(is_nonzero_decimal("2.5"));
        assert!(!is_nonzero_decimal("0.00"));
        assert!(!is_nonzero_decimal("two"));
    }

    fn refused_codes(scalar: &str, multiple_of: &str) -> TestResult<Vec<String>> {
        let type_use: ScalarTypeUse = serde_json::from_value(json!({
            "type": scalar,
            "refinements": { "multipleOf": multiple_of },
            "normalized": scalar,
        }))?;
        let mut refusals = Refusals::new(TARGET);

        integer_step_of_member(&type_use, &IrLocation::root(), &mut refusals)?;

        Ok(refusals
            .into_refusals()
            .into_iter()
            .map(|refusal| refusal.code)
            .collect())
    }

    #[test]
    fn a_member_step_is_refused_on_a_number_and_beyond_the_int_range() -> TestResult {
        assert_eq!(refused_codes("number", "0.5")?, ["multipleOf.invalid"]);
        assert_eq!(
            refused_codes("integer", "1e19")?,
            ["multipleOf.wide.unsupported"]
        );
        assert_eq!(refused_codes("integer", "2.5")?, Vec::<String>::new());

        Ok(())
    }
}
