package seampact

import (
	"math"
	"math/big"
	"strconv"
	"strings"
)

// maxDecimalShift is the largest power of ten an int64 holds.
const maxDecimalShift = 18

// decimal is coefficient * 10^exponent.
type decimal struct {
	coefficient int64
	exponent    int
}

// shortestDecimal is the shortest decimal that reads back to the double; it is false for what is not a finite number.
func shortestDecimal(number float64) (decimal, bool) {
	mantissa, exponentText, _ := strings.Cut(strconv.FormatFloat(number, 'e', -1, 64), "e")
	integral, fraction, _ := strings.Cut(mantissa, ".")

	coefficient, coefficientErr := strconv.ParseInt(integral+fraction, 10, 64)
	exponent, exponentErr := strconv.Atoi(exponentText)

	return decimal{coefficient, exponent - len(fraction)}, coefficientErr == nil && exponentErr == nil
}

// decimalOf is false for a number whose digits do not fit in an int64.
func decimalOf(exact *big.Rat) (decimal, bool) {
	places, isDecimal := exact.FloatPrec()
	if !isDecimal || places > maxDecimalShift {
		return decimal{}, false
	}

	coefficient := new(big.Rat).Mul(exact, new(big.Rat).SetInt64(powerOfTen(places))).Num()

	return decimal{coefficient.Int64(), -places}, coefficient.IsInt64()
}

// at is the coefficient for a lower exponent; it is false when an int64 does not hold it.
func (d decimal) at(exponent int) (int64, bool) {
	shift := d.exponent - exponent
	if shift > maxDecimalShift {
		return 0, false
	}

	power := powerOfTen(shift)
	limit := math.MaxInt64 / power

	return d.coefficient * power, d.coefficient >= -limit && d.coefficient <= limit
}

// isMultipleOf answers when both numbers fit in an int64 at a common scale, which known says.
func (d decimal) isMultipleOf(divisor decimal) (isMultiple, known bool) {
	exponent := min(d.exponent, divisor.exponent)
	dividend, fits := d.at(exponent)
	scaledDivisor, divisorFits := divisor.at(exponent)

	if !fits || !divisorFits {
		return false, false
	}

	return dividend%scaledDivisor == 0, true
}

func powerOfTen(exponent int) int64 {
	power := int64(1)
	for range exponent {
		power *= 10
	}

	return power
}
