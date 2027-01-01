package seampactecho

import (
	"net/http"
	"net/url"
	"strings"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

// Router is what Register needs of *echo.Echo, and RegisterGroup of *echo.Group. For generated code.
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

	// A text with a % that starts no escape has no decoded form: it is matched as received only.
	decoded, err := url.PathUnescape(template)
	if err != nil || decoded == template || !isWrittenByGo(decoded, template) {
		return []string{received}
	}

	return []string{received, echoSyntax.Replace(decoded)}
}

func receivedPath(template string) string { return echoPaths(template)[0] }

// decodedPath is the received one again for a path that needs one route.
func decodedPath(template string) string {
	paths := echoPaths(template)

	return paths[len(paths)-1]
}

// isWrittenByGo tells whether Go encodes a decoded path as the template does, which leaves URL.RawPath empty.
func isWrittenByGo(decoded, template string) bool {
	written := &url.URL{Path: placeholderMarks.Replace(decoded)}

	return written.EscapedPath() == placeholderMarks.Replace(template)
}
