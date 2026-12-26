package seampact

import (
	"bytes"
	"encoding/json/jsontext"
	"errors"
	"io"
	"strconv"
)

// maxJSONDepth is the deepest nesting read, as on the other servers: every later step recurses over the value.
const maxJSONDepth = 512

const (
	kindNull   = jsontext.KindNull
	kindFalse  = jsontext.KindFalse
	kindTrue   = jsontext.KindTrue
	kindText   = jsontext.KindString
	kindNumber = jsontext.KindNumber
	kindObject = jsontext.KindBeginObject
	kindArray  = jsontext.KindBeginArray
)

// These say nothing of the body: a parser's own message quotes it.
var (
	errNotStrictJSON = errors.New("the body is not one strict JSON value")
	errTooDeep       = errors.New("the JSON body nests too deep")
)

// Value is one decoded JSON value of a request, which the generated checks read. It prints as [redacted].
type Value struct {
	redacted

	kind jsontext.Kind
	// text is a string in valid UTF-8, or a number as the client wrote it.
	text    string
	items   []Value
	members []member
}

// member is one member of an object. An object keeps the client's order and never holds a name twice.
type member struct {
	name  string
	value Value
}

func findMember(members []member, name string) (Value, bool) {
	for _, each := range members {
		if each.name == name {
			return each.value, true
		}
	}

	return Value{}, false
}

// textValue is a string. What is not UTF-8 in it is repaired.
func textValue(text string) Value { return Value{kind: kindText, text: repairedUTF8(text)} }

func integerValue[T int | int64](integer T) Value {
	return Value{kind: kindNumber, text: strconv.FormatInt(int64(integer), 10)}
}

// decodeJSON reads one JSON value: bytes after it, a name twice, a lone surrogate, a number past every double or a
// nesting past maxJSONDepth is an error.
func decodeJSON(body []byte) (Value, error) {
	decoder := jsontext.NewDecoder(bytes.NewBuffer(body))

	value, err := readValue(decoder)
	if err != nil {
		return Value{}, err
	}

	if _, err := decoder.ReadToken(); !errors.Is(err, io.EOF) {
		return Value{}, errNotStrictJSON
	}

	return value, nil
}

func readValue(decoder *jsontext.Decoder) (Value, error) {
	token, err := decoder.ReadToken()
	if err != nil {
		return Value{}, errNotStrictJSON
	}

	switch token.Kind() {
	case kindText:
		return Value{kind: kindText, text: token.String()}, nil
	case kindNumber:
		return numberValue(token.String())
	case kindArray, kindObject:
		if decoder.StackDepth() > maxJSONDepth {
			return Value{}, errTooDeep
		}

		return readContainer(decoder, token.Kind())
	default:
		return Value{kind: token.Kind()}, nil
	}
}

func readContainer(decoder *jsontext.Decoder, kind jsontext.Kind) (Value, error) {
	container := Value{kind: kind}

	for {
		switch decoder.PeekKind() {
		case jsontext.KindEndArray, jsontext.KindEndObject:
			if _, err := decoder.ReadToken(); err != nil {
				return Value{}, errNotStrictJSON
			}

			return container, nil
		default:
			if err := container.readChild(decoder); err != nil {
				return Value{}, err
			}
		}
	}
}

func (v *Value) readChild(decoder *jsontext.Decoder) error {
	if v.kind == kindArray {
		item, err := readValue(decoder)
		v.items = append(v.items, item)

		return err
	}

	token, err := decoder.ReadToken()
	if err != nil {
		return errNotStrictJSON
	}

	// The token is only valid until the next read.
	name := token.String()
	value, err := readValue(decoder)
	v.members = append(v.members, member{name: name, value: value})

	return err
}
