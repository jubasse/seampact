package seampact

import (
	"strings"
	"unicode/utf8"
)

// repairedUTF8 replaces what is not UTF-8 by U+FFFD, as the WHATWG decoder of the Node servers does: one for each
// start of a character that was cut, where strings.ToValidUTF8 writes one for a whole run. The digests of the two
// servers have to agree.
func repairedUTF8(text string) string {
	if utf8.ValidString(text) {
		return text
	}

	var repaired strings.Builder

	for len(text) > 0 {
		character, size := utf8.DecodeRuneInString(text)
		if character == utf8.RuneError && size == 1 {
			size = invalidSequenceLength(text)
		}

		repaired.WriteRune(character)

		text = text[size:]
	}

	return repaired.String()
}

// invalidSequenceLength counts the bytes of an invalid sequence that could have started a character (Unicode table 3-7).
func invalidSequenceLength(text string) int {
	continuations := 0
	lowest, highest := byte(0x80), byte(0xBF)

	switch lead := text[0]; {
	case lead >= 0xC2 && lead <= 0xDF:
		continuations = 1
	case lead >= 0xE0 && lead <= 0xEF:
		continuations = 2
	case lead >= 0xF0 && lead <= 0xF4:
		continuations = 3
	}

	switch text[0] {
	case 0xE0:
		lowest = 0xA0
	case 0xED:
		highest = 0x9F
	case 0xF0:
		lowest = 0x90
	case 0xF4:
		highest = 0x8F
	}

	length := 1

	for length <= continuations && length < len(text) && text[length] >= lowest && text[length] <= highest {
		length++
		lowest, highest = 0x80, 0xBF
	}

	return length
}
