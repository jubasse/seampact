//! A bound of the contract as the literal a compiled target compares with.

use seampact_diagnostics::InternalError;

use crate::validators::ScalarBase;

/// 2^53, just past the integers a server reads.
const PAST_EVERY_INTEGER: f64 = 9_007_199_254_740_992.0;

/// The bound `written` in the contract as a literal of the type of the value, for a language that writes a double as
/// Rust and Go do.
///
/// An integer compares with an integer: `round` gives the one that keeps the same values.
///
/// # Errors
///
/// [`InternalError`] when `written` is no number, which the IR should not hold.
pub fn bound_literal(
    written: &str,
    base: ScalarBase,
    round: impl FnOnce(f64) -> f64,
) -> Result<String, InternalError> {
    let bound: f64 = written.parse().map_err(|_| {
        InternalError::new(format!(
            "the bound '{written}' of the contract is no number"
        ))
    })?;

    if base != ScalarBase::Integer {
        return Ok(format!("{bound:?}"));
    }

    // No integer read reaches 2^53. Adding 0 removes the sign of a negative zero.
    let whole = round(bound).clamp(-PAST_EVERY_INTEGER, PAST_EVERY_INTEGER) + 0.0;

    Ok(format!("{whole:.0}"))
}
