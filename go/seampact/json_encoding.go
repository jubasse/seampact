package seampact

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
)

// unsignedZero writes a negative zero as JSON.stringify does, without its sign.
var unsignedZero = json.WithMarshalers(json.MarshalToFunc(func(encoder *jsontext.Encoder, number float64) error {
	if number != 0 {
		return errors.ErrUnsupported
	}

	return encoder.WriteToken(jsontext.Int(0))
}))

// jsonValueOf is a Go value as the JSON a reply writes.
func jsonValueOf(value any) (jsonValue, error) {
	encoded, err := encodeJSON(value)
	if err != nil {
		return jsonValue{}, err
	}

	decoded, err := decodeJSON(encoded)
	if err != nil {
		return jsonValue{}, fmt.Errorf("read back the JSON of a %T: %w", value, err)
	}

	return decoded, nil
}

// encodeJSON sorts the names of a map, so that equal replies have equal bytes, and one strong ETag.
// Of a RestrictedBody it writes what is left.
func encodeJSON(value any) ([]byte, error) {
	if restricted, isRestricted := value.(*RestrictedBody); isRestricted {
		return appendJSON(nil, restricted.value), nil
	}

	encoded, err := json.Marshal(value, json.Deterministic(true), unsignedZero)
	if err != nil {
		return nil, fmt.Errorf("write a %T as JSON: %w", value, err)
	}

	return encoded, nil
}

// appendJSON writes a value with its members and its numbers as they are.
func appendJSON(out []byte, value jsonValue) []byte {
	switch value.kind {
	case kindNumber:
		return append(out, value.text...)
	case kindArray:
		out = append(out, '[')

		for position, item := range value.items {
			if position > 0 {
				out = append(out, ',')
			}

			out = appendJSON(out, item)
		}

		return append(out, ']')
	case kindObject:
		out = append(out, '{')

		for position, each := range value.members {
			if position > 0 {
				out = append(out, ',')
			}

			out = append(appendCanonicalText(out, each.name), ':')
			out = appendJSON(out, each.value)
		}

		return append(out, '}')
	default:
		return appendCanonical(out, value)
	}
}
