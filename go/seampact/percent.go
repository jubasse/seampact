package seampact

import "strings"

const escapeLength = len("%41")

// percentDecoded undoes the escapes of a text. A malformed one stays as it is, and wellFormed is then false.
func percentDecoded(text string) (decoded string, wellFormed bool) {
	if !strings.Contains(text, "%") {
		return text, true
	}

	var out strings.Builder

	wellFormed = true

	for position := 0; position < len(text); position++ {
		if text[position] != '%' {
			out.WriteByte(text[position])
			continue
		}

		value, isEscape := escapedByte(text[position:])
		if !isEscape {
			wellFormed = false
			value = '%'
		} else {
			position += escapeLength - 1
		}

		out.WriteByte(value)
	}

	return out.String(), wellFormed
}

func escapedByte(text string) (byte, bool) {
	if len(text) < escapeLength {
		return 0, false
	}

	high, isHighDigit := hexDigit(text[1])
	low, isLowDigit := hexDigit(text[2])

	return high<<4 | low, isHighDigit && isLowDigit
}

func hexDigit(character byte) (byte, bool) {
	switch {
	case character >= '0' && character <= '9':
		return character - '0', true
	case character >= 'a' && character <= 'f':
		return character - 'a' + 10, true
	case character >= 'A' && character <= 'F':
		return character - 'A' + 10, true
	default:
		return 0, false
	}
}
