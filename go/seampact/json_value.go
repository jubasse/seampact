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

// jsonValue is one decoded JSON value of a request, which the generated checks read. It prints as [redacted].
type jsonValue struct {
	redacted

	kind jsontext.Kind
	// text is a string in valid UTF-8, or a number as the client wrote it.
	text    string
	items   []jsonValue
	members []member
}

// member is one member of an object. An object keeps the client's order and never holds a name twice.
type member struct {
	name  string
	value jsonValue
}

func findMember(members []member, name string) (jsonValue, bool) {
	for _, each := range members {
		if each.name == name {
			return each.value, true
		}
	}

	return jsonValue{}, false
}

// textValue is a string. What is not UTF-8 in it is repaired.
func textValue(text string) jsonValue { return jsonValue{kind: kindText, text: repairedUTF8(text)} }

func integerValue[T int | int64](integer T) jsonValue {
	return jsonValue{kind: kindNumber, text: strconv.FormatInt(int64(integer), 10)}
}

// decodeJSON reads one JSON value: bytes after it, a name twice, a lone surrogate, a number past every double or a
// nesting past maxJSONDepth is an error.
func decodeJSON(body []byte) (jsonValue, error) {
	decoder := jsontext.NewDecoder(bytes.NewBuffer(body))

	value, err := readValue(decoder)
	if err != nil {
		return jsonValue{}, err
	}

	if _, err := decoder.ReadToken(); !errors.Is(err, io.EOF) {
		return jsonValue{}, errNotStrictJSON
	}

	return value, nil
}

func readValue(decoder *jsontext.Decoder) (jsonValue, error) {
	token, err := decoder.ReadToken()
	if err != nil {
		return jsonValue{}, errNotStrictJSON
	}

	switch token.Kind() {
	case kindText:
		return jsonValue{kind: kindText, text: token.String()}, nil
	case kindNumber:
		return numberValue(token.String())
	case kindArray, kindObject:
		if decoder.StackDepth() > maxJSONDepth {
			return jsonValue{}, errTooDeep
		}

		return readContainer(decoder, token.Kind())
	default:
		return jsonValue{kind: token.Kind()}, nil
	}
}

func readContainer(decoder *jsontext.Decoder, kind jsontext.Kind) (jsonValue, error) {
	container := jsonValue{kind: kind}

	for {
		switch decoder.PeekKind() {
		case jsontext.KindEndArray, jsontext.KindEndObject:
			if _, err := decoder.ReadToken(); err != nil {
				return jsonValue{}, errNotStrictJSON
			}

			return container, nil
		default:
			if err := container.readChild(decoder); err != nil {
				return jsonValue{}, err
			}
		}
	}
}

func (v *jsonValue) readChild(decoder *jsontext.Decoder) error {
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
