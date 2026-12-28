package seampact

import "strings"

// ScalarForm is how a parameter writes one value. For generated code.
type ScalarForm int

// The forms of one value. A text that does not decode stays text, for the input checks to report it.
const (
	ScalarText ScalarForm = iota
	ScalarNumber
	ScalarBoolean
)

// ListForm is how a parameter writes a list. For generated code.
type ListForm int

// The forms of a list.
const (
	// NoList is one value.
	NoList ListForm = iota
	// CommaList is one member whose items are separated by commas, as tag=a,b.
	CommaList
	// RepeatedList is a query member per item, as tag=a&tag=b.
	RepeatedList
)

const listSeparator = ","

// Parameter is a path, query or header parameter the contract declares. For generated code.
type Parameter struct {
	// Name is the declared one, in lower case for a header.
	Name   string
	Scalar ScalarForm
	List   ListForm
}

// findParameter is the zero Parameter, one text, for a name the contract does not declare.
func findParameter(parameters []Parameter, name string) Parameter {
	for _, parameter := range parameters {
		if parameter.Name == name {
			return parameter
		}
	}

	return Parameter{}
}

// decode reads one occurrence of the parameter; of a repeated list, one item. A comma list is split while still
// encoded, so that an encoded comma belongs to its item.
func (p Parameter) decode(encoded string, decodeText func(string) string) jsonValue {
	if p.List != CommaList {
		return p.Scalar.decode(decodeText(encoded))
	}

	list := jsonValue{kind: kindArray}

	if encoded == "" {
		return list
	}

	list.items = make([]jsonValue, 0, strings.Count(encoded, listSeparator)+1)

	for item := range strings.SplitSeq(encoded, listSeparator) {
		list.items = append(list.items, p.Scalar.decode(decodeText(item)))
	}

	return list
}

func (f ScalarForm) decode(text string) jsonValue {
	switch {
	case f == ScalarNumber:
		if number, isNumber := parseNumber(text); isNumber {
			return number
		}
	case f == ScalarBoolean && text == "true":
		return jsonValue{kind: kindTrue}
	case f == ScalarBoolean && text == "false":
		return jsonValue{kind: kindFalse}
	}

	return textValue(text)
}
