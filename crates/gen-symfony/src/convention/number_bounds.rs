//! The number bounds of a member and the Symfony comparison constraint that checks each
//! (`NumberBounds.php`): one constraint per bound and never `Range`, so each violation carries
//! its own rule.

use seampact_ir::Refinements;
use seampact_plan::server_forms::Refusals;
use seampact_target::IrLocation;

const INVALID_VALUE_CODE: &str = "ir.value.invalid";

/// A bound of a number: its contract rule and the constraint that checks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberBound {
    /// `minimum`.
    Minimum,
    /// `maximum`.
    Maximum,
    /// `exclusiveMinimum`.
    ExclusiveMinimum,
    /// `exclusiveMaximum`.
    ExclusiveMaximum,
}

impl NumberBound {
    /// The contract rule's name.
    pub(crate) const fn contract_rule(self) -> &'static str {
        match self {
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::ExclusiveMinimum => "exclusiveMinimum",
            Self::ExclusiveMaximum => "exclusiveMaximum",
        }
    }

    /// The Symfony constraint that checks the bound.
    pub(crate) const fn constraint(self) -> &'static str {
        match self {
            Self::Minimum => "GreaterThanOrEqual",
            Self::Maximum => "LessThanOrEqual",
            Self::ExclusiveMinimum => "GreaterThan",
            Self::ExclusiveMaximum => "LessThan",
        }
    }

    /// The runtime's rule constant of the bound (`EXCLUSIVE_MINIMUM`).
    pub(crate) const fn rule_constant(self) -> &'static str {
        match self {
            Self::Minimum => "MINIMUM",
            Self::Maximum => "MAXIMUM",
            Self::ExclusiveMinimum => "EXCLUSIVE_MINIMUM",
            Self::ExclusiveMaximum => "EXCLUSIVE_MAXIMUM",
        }
    }
}

/// The bounds `refinements` declares, each with its decimal as written in the IR.
pub(crate) fn declared_bounds(refinements: &Refinements) -> Vec<(NumberBound, &str)> {
    [
        (NumberBound::Minimum, &refinements.minimum),
        (NumberBound::Maximum, &refinements.maximum),
        (
            NumberBound::ExclusiveMinimum,
            &refinements.exclusive_minimum,
        ),
        (
            NumberBound::ExclusiveMaximum,
            &refinements.exclusive_maximum,
        ),
    ]
    .into_iter()
    .filter_map(|(bound, literal)| literal.as_ref().map(|literal| (bound, literal.as_str())))
    .collect()
}

/// The bounds of `refinements`, each a decimal literal PHP reads as a number; one that is not is
/// refused at `at` and left out.
pub(crate) fn valid_bounds<'refinements>(
    refinements: &'refinements Refinements,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Vec<(NumberBound, &'refinements str)> {
    let mut bounds = Vec::new();

    for (bound, decimal) in declared_bounds(refinements) {
        if is_decimal(decimal) {
            bounds.push((bound, decimal));

            continue;
        }

        let rule = bound.contract_rule();

        refusals.inconsistent(
            INVALID_VALUE_CODE,
            &format!("The {rule} '{decimal}' is not a decimal number"),
            &at.below(&["refinements", rule]),
        );
    }

    bounds
}

/// Whether `literal` is `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, a decimal literal PHP
/// reads as a number.
pub(crate) fn is_decimal(literal: &str) -> bool {
    let unsigned = literal.strip_prefix('-').unwrap_or(literal);
    let (mantissa, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (unsigned, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };

    is_whole_part(whole)
        && fraction.is_none_or(is_digits)
        && exponent
            .is_none_or(|exponent| is_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)))
}

fn is_whole_part(text: &str) -> bool {
    text == "0" || (is_digits(text) && !text.starts_with('0'))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|character| character.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decimal_literal_has_a_whole_part_without_leading_zeros_and_optional_fraction_and_exponent()
    {
        for literal in ["0", "-3", "12", "1.5", "-0.25", "1e3", "2.5E-4", "10E+2"] {
            assert!(is_decimal(literal), "{literal}");
        }

        for literal in [
            "", "-", "01", "1.", ".5", "1e", "1e+", "0x10", "1.5.2", "+1", "NaN",
        ] {
            assert!(!is_decimal(literal), "{literal}");
        }
    }
}
