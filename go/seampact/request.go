package seampact

import (
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
)

// Request is what an adapter gives the core of a request: no framework type and no writer. It prints as [redacted]. For
// adapters.
type Request struct {
	redacted

	Method string
	// ReceivedPath is the path before the framework decodes or normalises it, as the function of that name reads it.
	ReceivedPath string
	// RawQuery is the query as received, without its question mark.
	RawQuery string
	Header   http.Header
	// ContentLength and TransferEncoding are those of the http.Request, which holds them apart from its Header.
	ContentLength    int64
	TransferEncoding []string
	// Body may be nil.
	Body io.Reader
	// TooLarge tells which read errors are a body limit of the framework, or is nil. *http.MaxBytesError always is one.
	TooLarge func(err error) bool
	// ReportUnexpected gives the app an error the contract does not declare. The default logs it through slog.
	ReportUnexpected func(err error, failure Failure)
}

// ReceivedPath is the path of a request as its client sent it, still percent-encoded. For adapters.
//
// EscapedPath alone does not give it: on a RawPath with a byte Go would have encoded, or left behind by a rewrite of
// Path, it encodes the decoded path again, where %2F has become a separator.
func ReceivedPath(received *url.URL) string {
	if received.RawPath != "" {
		return received.RawPath
	}

	// Without a RawPath, the path was sent exactly as Go encodes it.
	return received.EscapedPath()
}

func (r Request) announcesBody() bool { return r.ContentLength > 0 || len(r.TransferEncoding) > 0 }

// RequestContract is what the contract says of an operation's request. For generated code.
type RequestContract struct {
	// Template is the path with its base path and its parameters, as /v1/tasks/{taskId}; its texts are percent-encoded.
	Template string
	// Path gives the form of the template's parameters. One it does not list is a text.
	Path    []Parameter
	Query   []Parameter
	Headers []Parameter
	// Body is nil for an operation without one: a body sent all the same is never read.
	Body *BodyContract
}

// Why step 1 of the check order refuses a request, beside payloadTooLargeError and malformedError.
var (
	// errUnknownRoute is the 404 of a path that is not the operation's.
	errUnknownRoute = errors.New("no operation has this path")
	// errUnsupportedMedia is the 415 of a media type, a charset or a content coding the operation does not read.
	errUnsupportedMedia = errors.New("the media type of the body is not supported")
)

var errNotUTF8 = errors.New("the text is not UTF-8")

// payloadTooLargeError is the 413.
type payloadTooLargeError struct{ limitBytes int64 }

func (e payloadTooLargeError) Error() string {
	return fmt.Sprintf("the body is over %d bytes", e.limitBytes)
}

// malformedError is the 400 of a path parameter or a body that cannot be read at all.
type malformedError struct {
	issue issue
	cause error
}

func (e *malformedError) Error() string {
	return fmt.Sprintf("the %s cannot be read at %q: %v", e.issue.In, e.issue.Pointer, e.cause)
}

func (e *malformedError) Unwrap() error { return e.cause }

// decodedRequest is a request in the contract's types, not checked yet.
type decodedRequest struct {
	redacted

	// path, query and headers are objects by parameter name. The query keeps undeclared members, the headers do not.
	path, query, headers jsonValue
	// body is nil without a body, which differs from a null one.
	body *jsonValue
	// rawBody is what a signature covers, when the contract keeps it.
	rawBody []byte
}

// decode is step 1 of the check order. The path and the headers refuse a request before its body is read.
func (c RequestContract) decode(request Request) (decodedRequest, error) {
	sent, isMatch := matchPath(c.Template, request.ReceivedPath)
	if !isMatch {
		return decodedRequest{}, errUnknownRoute
	}

	path, err := decodePath(c.Path, sent)
	if err != nil {
		return decodedRequest{}, err
	}

	decoded := decodedRequest{path: path}

	if c.Body != nil {
		body, err := c.Body.decode(request)
		if err != nil {
			return decodedRequest{}, err
		}

		decoded.body, decoded.rawBody = body.value, body.raw
	}

	decoded.query = decodeQuery(c.Query, request.RawQuery)
	decoded.headers = decodeHeaders(c.Headers, request.Header)

	return decoded, nil
}
