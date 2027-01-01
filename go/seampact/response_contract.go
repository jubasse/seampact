package seampact

import (
	"fmt"
	"maps"
	"net/http"
	"slices"
	"strings"
)

// ResponseContract is a success the contract declares. For generated code.
type ResponseContract struct {
	Status int
	// Media is the reply's Content-Type, empty for a reply without a body.
	Media string
	// Envelope reads the slots payload, status and path, the path being the raw one. It is nil when the payload is the
	// body.
	Envelope Template
	// AbsentNull writes null for a member of the envelope without a value, which is left out otherwise.
	AbsentNull bool
	// ETag gives the reply a strong ETag, unless the handler's result has its own, and answers If-None-Match.
	ETag bool
	// Restricted is true for a body with a member that asks a right. Two callers may then hold one tag of a handler or of
	// a version for two bodies, so only the tag of the bytes answers If-None-Match.
	Restricted bool
	// SuccessHeaders names the headers a 304 does not carry, as those of a deprecation.
	SuccessHeaders []string
}

// reply encodes a handler's result. Its error is an unexpected one.
func (c ResponseContract) reply(result Reply, request Request) (StoredResponse, error) {
	header, err := sendableHeader(result.Header)
	if err != nil {
		return StoredResponse{}, err
	}

	if c.Media == "" {
		if result.Body != nil {
			return StoredResponse{}, fmt.Errorf("a reply of status %d has no body, but the result holds a %T", c.Status, result.Body)
		}

		return StoredResponse{Status: c.Status, Header: header}, nil
	}

	body, err := c.body(result.Body, request.ReceivedPath)
	if err != nil {
		return StoredResponse{}, err
	}

	header.Set("Content-Type", c.Media)

	if c.ETag && c.isKnownToClient(header, body, request.Header) {
		return StoredResponse{Status: http.StatusNotModified, Header: header}, nil
	}

	return StoredResponse{Status: c.Status, Header: header, Body: body}, nil
}

func (c ResponseContract) body(payload any, rawPath string) ([]byte, error) {
	if c.Envelope == nil {
		return encodeJSON(payload)
	}

	value, err := jsonValueOf(payload)
	if err != nil {
		return nil, err
	}

	slots := []member{
		{name: "payload", value: value},
		{name: "status", value: integerValue(c.Status)},
		{name: "path", value: textValue(rawPath)},
	}

	return appendJSON(nil, renderBody(c.Envelope, templateScope{slots: slots, absentNull: c.AbsentNull})), nil
}

// isKnownToClient adds the ETag, and makes the header the one of a 304 when the request already holds that tag and the
// tag tells the bodies of two callers apart.
func (c ResponseContract) isKnownToClient(header http.Header, body []byte, sent http.Header) bool {
	tag := header.Get("ETag")
	if tag != "" && c.Restricted {
		return false
	}

	if tag == "" {
		tag = strongETag(body)
		header.Set("ETag", tag)
	}

	if !holdsTag(sent.Values("If-None-Match"), tag) {
		return false
	}

	header.Del("Content-Type")

	for _, name := range c.SuccessHeaders {
		header.Del(name)
	}

	return true
}

// holdsTag reads an If-None-Match, whose comparison is weak.
func holdsTag(ifNoneMatch []string, tag string) bool {
	for _, value := range ifNoneMatch {
		for candidate := range strings.SplitSeq(value, ",") {
			candidate = strings.TrimSpace(candidate)

			if candidate == "*" || candidate == tag || candidate == "W/"+tag {
				return true
			}
		}
	}

	return false
}

// sendableHeader copies the header of a handler's result under canonical names. It refuses a control character, with
// which a value could write headers of its own, and names the header, never the value.
func sendableHeader(answered http.Header) (http.Header, error) {
	header := make(http.Header, len(answered))

	for _, name := range slices.Sorted(maps.Keys(answered)) {
		for _, value := range answered[name] {
			if strings.ContainsFunc(value, isControl) {
				return nil, fmt.Errorf("the handler answered a %q header with a control character; remove it from the value", name)
			}

			header.Add(name, value)
		}
	}

	return header, nil
}

func isControl(character rune) bool {
	const deleteCharacter = 0x7f

	return character < ' ' && character != '\t' || character == deleteCharacter
}
