package seampact

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"log/slog"
)

const absentText = "absent"

// Optional is a member that may be absent, null or a value. Its zero value is absent.
type Optional[T any] struct {
	value T
	state optionalState
}

type optionalState uint8

const (
	optionalAbsent optionalState = iota
	optionalNull
	optionalValue
)

// Some is a present value.
func Some[T any](value T) Optional[T] { return Optional[T]{value: value, state: optionalValue} }

// Null is a present null.
func Null[T any]() Optional[T] { return Optional[T]{state: optionalNull} }

// Get returns the value; it is false when the member is absent or null.
func (o Optional[T]) Get() (T, bool) { return o.value, o.state == optionalValue }

// IsNull reports a present null.
func (o Optional[T]) IsNull() bool { return o.state == optionalNull }

// IsZero reports an absent member, which the omitzero tag then leaves out.
func (o Optional[T]) IsZero() bool { return o.state == optionalAbsent }

// ValidatorValue is what the validator library reads in place of the member: a pointer to a copy of the value, nil when
// the member is absent or null.
func (o Optional[T]) ValidatorValue() any {
	if o.state != optionalValue {
		return (*T)(nil)
	}

	return &o.value
}

// MarshalJSONTo writes the value, or null without one.
func (o Optional[T]) MarshalJSONTo(encoder *jsontext.Encoder) error {
	if o.state != optionalValue {
		return encoder.WriteToken(jsontext.Null)
	}

	return json.MarshalEncode(encoder, o.value)
}

// UnmarshalJSONFrom reads null as a present null. A member the JSON leaves out stays as it was, absent in a new struct.
func (o *Optional[T]) UnmarshalJSONFrom(decoder *jsontext.Decoder) error {
	if decoder.PeekKind() == jsontext.KindNull {
		if err := decoder.SkipValue(); err != nil {
			return err
		}

		*o = Null[T]()

		return nil
	}

	var value T
	if err := json.UnmarshalDecode(decoder, &value); err != nil {
		return err
	}

	*o = Some(value)

	return nil
}

// Format prints the value as its own type does, so that a type which hides its content stays hidden.
func (o Optional[T]) Format(state fmt.State, verb rune) {
	switch o.state {
	case optionalValue:
		_, _ = fmt.Fprintf(state, fmt.FormatString(state, verb), o.value)
	case optionalNull:
		writeText(state, "null")
	default:
		writeText(state, absentText)
	}
}

// LogValue is the value as its own type logs it.
func (o Optional[T]) LogValue() slog.Value {
	switch o.state {
	case optionalValue:
		return slog.AnyValue(o.value)
	case optionalNull:
		return slog.AnyValue(nil)
	default:
		return slog.StringValue(absentText)
	}
}
