package seampactecho

import (
	"net/http"
	"net/url"
	"strings"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

// Router is what Register needs of *echo.Echo. For generated code.
type Router interface {
	AddRoute(route echo.Route) (echo.RouteInfo, error)
}

// Steps are the generated steps of one operation, after the transport step. For generated code.
type Steps func(c *echo.Context, x *seampact.Exchange) (seampact.StoredResponse, error)

// Route binds an operation to its steps. For generated code.
type Route struct {
	Operation *seampact.Operation
	Steps     Steps
}

func methodsOf(operation *seampact.Operation) []string {
	if operation.Method == http.MethodGet {
		return []string{http.MethodGet, http.MethodHead}
	}

	return []string{operation.Method}
}

var (
	echoSyntax       = strings.NewReplacer(":", `\:`, "{", ":", "}", "")
	placeholderMarks = strings.NewReplacer("{", "", "}", "")
)

// echoPaths are the echo routes of a contract path, whose texts are percent-encoded. echo matches the path as received
// when Go keeps it (URL.RawPath), and the decoded one when the client wrote it as Go does: a text Go writes encoded, as
// a%20b, needs both routes.
func echoPaths(template string) []string {
	received := echoSyntax.Replace(template)

	texts := placeholderMarks.Replace(template)

	decodedTexts, err := url.PathUnescape(texts)
	if err != nil || decodedTexts == texts || (&url.URL{Path: decodedTexts}).EscapedPath() != texts {
		return []string{received}
	}

	// It cannot fail: the same escapes were just read.
	decoded, err := url.PathUnescape(template)
	if err != nil {
		return []string{received}
	}

	return []string{received, echoSyntax.Replace(decoded)}
}
