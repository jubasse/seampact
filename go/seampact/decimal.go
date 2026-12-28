package seampact

import (
	"math/big"
	"math/bits"
	"strconv"
	"strings"
)

// maxDecimalShift is the largest power of ten an int64 holds.
const maxDecimalShift = 18

const decimalBase = 10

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

// isMultipleOf costs a few integer operations whatever the exponents: a body may hold a million numbers.
func (d decimal) isMultipleOf(divisor decimal) bool {
	dividend, modulus := magnitude(d.coefficient), magnitude(divisor.coefficient)
	shift := d.exponent - divisor.exponent

	if dividend == 0 {
		return true
	}

	// A divisor of a higher exponent holds a ten for each step, and the dividend has twenty digits at most.
	for ; shift < 0; shift++ {
		if dividend%decimalBase != 0 {
			return false
		}

		dividend /= decimalBase
	}

	return multiplyModulo(dividend%modulus, powerOfTenModulo(shift, modulus), modulus) == 0
}

func magnitude(coefficient int64) uint64 {
	if coefficient < 0 {
		return -uint64(coefficient) //nolint:gosec // The wrapped negation is exact, for the smallest int64 too.
	}

	return uint64(coefficient)
}

func powerOfTenModulo(exponent int, modulus uint64) uint64 {
	power, square := 1%modulus, decimalBase%modulus

	for ; exponent > 0; exponent /= 2 {
		if exponent%2 == 1 {
			power = multiplyModulo(power, square, modulus)
		}

		square = multiplyModulo(square, square, modulus)
	}

	return power
}

// multiplyModulo takes factors under the modulus.
func multiplyModulo(first, second, modulus uint64) uint64 {
	high, low := bits.Mul64(first, second)

	return bits.Rem64(high, low, modulus)
}

func powerOfTen(exponent int) int64 {
	power := int64(1)
	for range exponent {
		power *= decimalBase
	}

	return power
}
