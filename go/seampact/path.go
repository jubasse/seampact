package seampact

import (
	"strings"
	"unicode/utf8"
)

// rawParameter is a path parameter as received, still encoded.
type rawParameter struct{ name, encoded string }

// matchPath finds the parameters of a contract path, such as /v1/tasks/{taskId}, in the path as received. Frameworks
// match a decoded path or an empty parameter, so the route they chose proves nothing.
//
// A text of the template is found as is, still percent-encoded. A parameter is never empty, and fills its segment but
// for the texts the template puts around it, as in {taskId}:cancel.
func matchPath(template, rawPath string) ([]rawParameter, bool) {
	var parameters []rawParameter

	for {
		wanted, templateRest, templateGoesOn := strings.Cut(template, "/")
		sent, pathRest, pathGoesOn := strings.Cut(rawPath, "/")

		if templateGoesOn != pathGoesOn {
			return nil, false
		}

		before, afterBrace, isParameter := strings.Cut(wanted, "{")
		name, after, _ := strings.Cut(afterBrace, "}")

		switch {
		case !isParameter && sent != wanted:
			return nil, false
		case isParameter:
			encoded, matches := between(sent, before, after)
			if !matches {
				return nil, false
			}

			parameters = append(parameters, rawParameter{name: name, encoded: encoded})
		}

		if !templateGoesOn {
			return parameters, true
		}

		template, rawPath = templateRest, pathRest
	}
}

// between is the text, never empty, that has these two around it.
func between(text, before, after string) (string, bool) {
	rest, startsWell := strings.CutPrefix(text, before)
	inside, endsWell := strings.CutSuffix(rest, after)

	return inside, startsWell && endsWell && inside != ""
}

// decodePath gives the parameters of a matched path as an object. The error is the issue of the first that is not UTF-8.
func decodePath(declared []Parameter, sent []rawParameter) (jsonValue, error) {
	path := jsonValue{kind: kindObject}

	for _, raw := range sent {
		text, isUTF8 := decodePathText(raw.encoded)
		if !isUTF8 {
			return jsonValue{}, &malformedError{
				issue: issue{In: InPath, Pointer: pointerStep(raw.name), Rule: ruleType},
				cause: errNotUTF8,
			}
		}

		value := findParameter(declared, raw.name).decode(text, func(decoded string) string { return decoded })

		path.members = append(path.members, member{name: raw.name, value: value})
	}

	return path, nil
}

// decodePathText keeps a text with a malformed escape as received, as the Node servers do.
func decodePathText(encoded string) (string, bool) {
	text, isWellFormed := percentDecoded(encoded)
	if !isWellFormed {
		text = encoded
	}

	return text, utf8.ValidString(text)
}
