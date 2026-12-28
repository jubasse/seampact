package seampact

import (
	"encoding/json/jsontext"
	"strconv"
	"strings"
)

// maxInt64Digits is the length of the largest int64.
const maxInt64Digits = 19

// numberValue keeps the text of a number in JSON's grammar. One past every double is refused, as Node cannot hold it.
func numberValue(text string) (jsonValue, error) {
	if _, err := strconv.ParseFloat(text, 64); err != nil {
		return jsonValue{}, errNotStrictJSON
	}

	return jsonValue{kind: kindNumber, text: text}, nil
}

// parseNumber reads a parameter's text; it is false for what JSON does not write as a number, such as +1 or 0x10.
func parseNumber(text string) (jsonValue, bool) {
	if text == "" {
		return jsonValue{}, false
	}

	first, last := text[0], text[len(text)-1]
	startsAsNumber := first == '-' || isDigit(first)

	if !startsAsNumber || !isDigit(last) || !jsontext.Value(text).IsValid() {
		return jsonValue{}, false
	}

	number, err := numberValue(text)

	return number, err == nil
}

func isDigit(character byte) bool { return character >= '0' && character <= '9' }

// Float64 is the double nearest to a number; it is false for another value.
func (v jsonValue) Float64() (float64, bool) {
	if v.kind != kindNumber {
		return 0, false
	}

	double, err := strconv.ParseFloat(v.text, 64)

	return double, err == nil
}

// Int64 is the exact value of a whole number; it is false for another value, and past an int64. JSON Schema holds 1.0
// and 1e2 to be whole too. The digits are never read through a float64, which rounds them past 2^53.
func (v jsonValue) Int64() (int64, bool) {
	if v.kind != kindNumber {
		return 0, false
	}

	digits, isWhole := wholeDigits(v.text)
	if !isWhole {
		return 0, false
	}

	integer, err := strconv.ParseInt(digits, 10, 64)

	return integer, err == nil
}

// wholeDigits writes a number without fraction nor exponent; it is false for one that is not whole or has more digits
// than an int64.
func wholeDigits(text string) (string, bool) {
	unsigned, isNegative := strings.CutPrefix(text, "-")
	mantissa, exponentText, hasExponent := strings.Cut(strings.ToLower(unsigned), "e")
	integral, fraction, _ := strings.Cut(mantissa, ".")
	digits := strings.TrimLeft(integral+fraction, "0")
	significant := strings.TrimRight(digits, "0")

	if significant == "" {
		return "0", true
	}

	exponent := int64(0)

	if hasExponent {
		parsed, err := strconv.ParseInt(exponentText, 10, 32)
		if err != nil {
			return "", false
		}

		exponent = parsed
	}

	zeros := int64(len(digits)-len(significant)-len(fraction)) + exponent
	if zeros < 0 || int64(len(significant))+zeros > maxInt64Digits {
		return "", false
	}

	whole := significant + strings.Repeat("0", int(zeros))
	if isNegative {
		whole = "-" + whole
	}

	return whole, true
}
