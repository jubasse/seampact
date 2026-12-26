package seampact

import (
	"cmp"
	"fmt"
	"math/big"
	"regexp"
	"slices"
	"time"
	"unicode/utf8"
)

// Check is one rule of the contract on a value of its type. For generated code, which holds one per rule in a package
// variable.
type Check[T any] struct {
	rule  string
	holds func(value T) bool
}

// checked records every rule the value breaks, and gives the value back. Once no more issue is reported, the request is
// refused whatever the rest holds, so no check runs.
func checked[T any](at Cursor, value T, checks []Check[T]) T {
	if at.issues.isFull() {
		return value
	}

	for _, check := range checks {
		if !check.holds(value) {
			at.Refuse(check.rule)
		}
	}

	return value
}

// MinLength counts code points, as JSON Schema does.
func MinLength(minimum int) Check[string] {
	return Check[string]{"minLength", func(text string) bool { return utf8.RuneCountInString(text) >= minimum }}
}

// MaxLength counts code points, as JSON Schema does.
func MaxLength(maximum int) Check[string] {
	return Check[string]{"maxLength", func(text string) bool { return utf8.RuneCountInString(text) <= maximum }}
}

// Pattern is a pattern of the contract.
func Pattern(pattern *regexp.Regexp) Check[string] {
	return Check[string]{"pattern", pattern.MatchString}
}

// Format is a format of the contract that a pattern describes whole.
func Format(pattern *regexp.Regexp) Check[string] {
	return Check[string]{ruleFormat, pattern.MatchString}
}

// UUID is the uuid format, in either case.
func UUID() Check[string] { return Format(uuidText) }

// Date is the date format: a day of the calendar.
func Date() Check[string] { return Check[string]{ruleFormat, isDate} }

// OneOf is an enum.
func OneOf[T comparable](values ...T) Check[T] {
	return Check[T]{"enum", func(value T) bool { return slices.Contains(values, value) }}
}

// Minimum is an inclusive lower bound.
func Minimum[T int64 | float64](bound T) Check[T] {
	return Check[T]{"minimum", func(number T) bool { return cmp.Compare(number, bound) >= 0 }}
}

// Maximum is an inclusive upper bound.
func Maximum[T int64 | float64](bound T) Check[T] {
	return Check[T]{"maximum", func(number T) bool { return cmp.Compare(number, bound) <= 0 }}
}

// ExclusiveMinimum is a lower bound the value may not equal.
func ExclusiveMinimum[T int64 | float64](bound T) Check[T] {
	return Check[T]{"exclusiveMinimum", func(number T) bool { return number > bound }}
}

// ExclusiveMaximum is an upper bound the value may not equal.
func ExclusiveMaximum[T int64 | float64](bound T) Check[T] {
	return Check[T]{"exclusiveMaximum", func(number T) bool { return number < bound }}
}

// MultipleOf compares exact decimals, so 0.3 is a multiple of 0.1. Like regexp.MustCompile, it panics on a divisor
// that is not a positive decimal.
func MultipleOf[T int64 | float64](divisor string) Check[T] {
	exactDivisor, isDecimal := new(big.Rat).SetString(divisor)
	if !isDecimal || exactDivisor.Sign() <= 0 {
		panic(fmt.Sprintf("seampact: MultipleOf(%q) needs a positive decimal", divisor))
	}

	shortDivisor, isShort := decimalOf(exactDivisor)

	return Check[T]{"multipleOf", func(number T) bool {
		if short, fits := shortDecimal(number); isShort && fits {
			if isMultiple, known := short.isMultipleOf(shortDivisor); known {
				return isMultiple
			}
		}

		return isExactMultiple(number, exactDivisor)
	}}
}

func shortDecimal[T int64 | float64](number T) (decimal, bool) {
	if double, isDouble := any(number).(float64); isDouble {
		return shortestDecimal(double)
	}

	return decimal{coefficient: int64(number)}, true
}

// isExactMultiple holds for numbers of any size, and costs far more than an integer remainder.
func isExactMultiple[T int64 | float64](number T, divisor *big.Rat) bool {
	// %v writes a double as the shortest decimal that reads back to it.
	exact, isNumber := new(big.Rat).SetString(fmt.Sprintf("%v", number))

	return isNumber && exact.Quo(exact, divisor).IsInt()
}

// MinItems is the least length of a list.
func MinItems(minimum int) Check[int] {
	return Check[int]{"minItems", func(length int) bool { return length >= minimum }}
}

// MaxItems is the greatest length of a list.
func MaxItems(maximum int) Check[int] {
	return Check[int]{"maxItems", func(length int) bool { return length <= maximum }}
}

var (
	uuidText    = regexp.MustCompile(`^[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$`)
	int64Digits = regexp.MustCompile(`^-?(?:0|[1-9][0-9]*)$`)
	// dateTimeText leaves the day to time.Parse. A leap second is refused, as on the other servers.
	dateTimeText = regexp.MustCompile(
		`^(\d{4}-\d{2}-\d{2})[Tt]((?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d{1,9})?)([Zz]|[+-](?:[01]\d|2[0-3]):[0-5]\d)$`)
)

func isDate(text string) bool {
	_, err := time.Parse(time.DateOnly, text)

	return err == nil
}

func parseDateTime(text string) (time.Time, bool) {
	parts := dateTimeText.FindStringSubmatch(text)
	if parts == nil {
		return time.Time{}, false
	}

	offset := parts[3]
	if offset == "z" {
		offset = "Z"
	}

	instant, err := time.Parse(time.RFC3339Nano, parts[1]+"T"+parts[2]+offset)

	return instant, err == nil
}
