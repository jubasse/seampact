package seampact

import (
	"errors"
	"net/http"
	"strings"
)

const charsetParameter = "charset="

// BodyContract is the JSON body an operation accepts. For generated code.
type BodyContract struct {
	// Media is the media type, in lower case.
	Media string
	// LimitBytes bounds the body, both as received and once decompressed.
	LimitBytes int64
	// KeepRaw keeps the decompressed bytes, for a signature check.
	KeepRaw bool
}

type decodedBody struct {
	redacted

	// value is nil without a body, which differs from a null one.
	value *jsonValue
	raw   []byte
}

// decode reads the body. A request that announces one is refused on its headers before any byte is read; HTTP/2 may
// send one that no header announces, which counts only once a byte came.
func (c BodyContract) decode(request Request) (decodedBody, error) {
	coding, refusal := c.checkHeaders(request)
	if refusal != nil && request.announcesBody() {
		return decodedBody{}, refusal
	}

	encoded, err := c.read(request)
	if err != nil || len(encoded) == 0 {
		return decodedBody{}, err
	}

	if refusal != nil {
		return decodedBody{}, refusal
	}

	content, err := coding.decode(encoded, c.LimitBytes)
	if errors.Is(err, errOverLimit) {
		return decodedBody{}, c.tooLarge()
	}

	if err != nil {
		return decodedBody{}, malformedBody(err)
	}

	return c.parse(content)
}

func (c BodyContract) checkHeaders(request Request) (contentCoding, error) {
	contentType, _ := headerText(request.Header, "Content-Type")
	essence, parameters, _ := strings.Cut(contentType, ";")

	if strings.ToLower(strings.TrimSpace(essence)) != c.Media {
		return codingIdentity, errUnsupportedMedia
	}

	if request.ContentLength > c.LimitBytes {
		return codingIdentity, c.tooLarge()
	}

	if !isUTF8Charset(parameters) {
		return codingIdentity, errUnsupportedMedia
	}

	value, isSent := headerText(request.Header, "Content-Encoding")
	if !isSent {
		return codingIdentity, nil
	}

	coding, isKnown := parseContentCoding(value)
	if !isKnown {
		return codingIdentity, errUnsupportedMedia
	}

	return coding, nil
}

// isUTF8Charset is true for media type parameters without a charset.
func isUTF8Charset(parameters string) bool {
	for parameter := range strings.SplitSeq(parameters, ";") {
		name, isCharset := strings.CutPrefix(strings.ToLower(strings.TrimSpace(parameter)), charsetParameter)
		if isCharset {
			charset := strings.Trim(name, `"`)

			return charset == "utf-8" || charset == "utf8"
		}
	}

	return true
}

func (c BodyContract) read(request Request) ([]byte, error) {
	if request.Body == nil {
		return nil, nil
	}

	encoded, err := readAtMost(request.Body, c.LimitBytes)

	switch {
	case err == nil:
		return encoded, nil
	case errors.Is(err, errOverLimit) || request.isOverAppLimit(err):
		return nil, c.tooLarge()
	default:
		// The client left, or cut its chunks badly.
		return nil, malformedBody(err)
	}
}

func (c BodyContract) parse(content []byte) (decodedBody, error) {
	if len(content) == 0 {
		return decodedBody{}, nil
	}

	value, err := decodeJSON(content)
	if err != nil {
		return decodedBody{}, malformedBody(err)
	}

	body := decodedBody{value: &value}
	if c.KeepRaw {
		body.raw = content
	}

	return body, nil
}

func (c BodyContract) tooLarge() error { return payloadTooLargeError{limitBytes: c.LimitBytes} }

func malformedBody(cause error) error {
	return &malformedError{issue: issue{In: InBody, Rule: ruleType}, cause: cause}
}

// isOverAppLimit recognises the limit an app middleware put on the body before the boundary.
func (r Request) isOverAppLimit(err error) bool {
	if _, isLimit := errors.AsType[*http.MaxBytesError](err); isLimit {
		return true
	}

	return r.TooLarge != nil && r.TooLarge(err)
}
