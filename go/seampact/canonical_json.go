package seampact

import (
	"cmp"
	"encoding/json/jsontext"
	"math"
	"slices"
	"strconv"
	"unicode/utf8"
)

// firstSurrogate starts, in UTF-16, every character past the basic plane.
const firstSurrogate = 0xD800

// appendCanonical writes a value as JSON.stringify writes it once its members are sorted: the text every digest reads.
func appendCanonical(out []byte, value jsonValue) []byte {
	switch value.kind {
	case kindText:
		return appendCanonicalText(out, value.text)
	case kindNumber:
		number, _ := value.Float64()

		return appendNumber(out, number)
	case kindArray:
		return appendCanonicalList(out, value.items)
	case kindObject:
		return appendCanonicalObject(out, value.members)
	case kindTrue:
		return append(out, "true"...)
	case kindFalse:
		return append(out, "false"...)
	default:
		return append(out, "null"...)
	}
}

func appendCanonicalText(out []byte, text string) []byte {
	// The only error is for a text that is not UTF-8, which a Value never holds.
	out, _ = jsontext.AppendQuote(out, text)

	return out
}

// appendNumber writes a number as ECMAScript does, so a digest and a header read the same on every server.
func appendNumber(out []byte, number float64) []byte {
	if number == 0 {
		// jsontext keeps the sign of a negative zero, JSON.stringify does not.
		return append(out, '0')
	}

	return jsontext.AppendFloat(out, number, 64)
}

func appendCanonicalList(out []byte, items []jsonValue) []byte {
	out = append(out, '[')

	for position, item := range items {
		if position > 0 {
			out = append(out, ',')
		}

		out = appendCanonical(out, item)
	}

	return append(out, ']')
}

func appendCanonicalObject(out []byte, members []member) []byte {
	sorted := slices.Clone(members)
	slices.SortFunc(sorted, func(a, b member) int { return compareNames(a.name, b.name) })

	out = append(out, '{')

	for position, each := range sorted {
		if position > 0 {
			out = append(out, ',')
		}

		out = append(appendCanonicalText(out, each.name), ':')
		out = appendCanonical(out, each.value)
	}

	return append(out, '}')
}

// compareNames puts array-index names first in numeric order, as a JavaScript object keeps its own keys, then the
// others by UTF-16 code unit, as JavaScript sorts text.
func compareNames(a, b string) int {
	aIndex, aIsIndex := arrayIndex(a)
	bIndex, bIsIndex := arrayIndex(b)

	switch {
	case aIsIndex && bIsIndex:
		return cmp.Compare(aIndex, bIndex)
	case aIsIndex:
		return -1
	case bIsIndex:
		return 1
	default:
		return compareUTF16(a, b)
	}
}

// arrayIndex is the array index a name spells: an integer below 2^32 - 1 without a leading zero.
func arrayIndex(name string) (uint64, bool) {
	const longestIndex = len("4294967294")

	if name == "" || len(name) > longestIndex || len(name) > 1 && name[0] == '0' {
		return 0, false
	}

	for position := range len(name) {
		if !isDigit(name[position]) {
			return 0, false
		}
	}

	index, err := strconv.ParseUint(name, 10, 64)

	return index, err == nil && index < math.MaxUint32
}

func compareUTF16(a, b string) int {
	for a != "" && b != "" {
		aCharacter, aSize := utf8.DecodeRuneInString(a)
		bCharacter, bSize := utf8.DecodeRuneInString(b)

		if aCharacter != bCharacter {
			return cmp.Or(
				cmp.Compare(firstUnit(aCharacter), firstUnit(bCharacter)),
				cmp.Compare(aCharacter, bCharacter),
			)
		}

		a, b = a[aSize:], b[bSize:]
	}

	return cmp.Compare(len(a), len(b))
}

// firstUnit orders a character among those of the basic plane; two past it compare by their own order.
func firstUnit(character rune) rune {
	if character > math.MaxUint16 {
		return firstSurrogate
	}

	return character
}
