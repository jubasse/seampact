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
	echoSyntax    = strings.NewReplacer(":", `\:`, "{", ":", "}", "")
	echoTextColon = strings.NewReplacer(":", `\:`)
)

// echoPaths are the echo routes of a contract path, whose texts are percent-encoded. echo matches the path as received
// when Go keeps it (URL.RawPath), and the decoded one when the client wrote it as Go does: a text Go writes encoded, as
// a%20b, needs both routes.
func echoPaths(template string) []string {
	received := echoSyntax.Replace(template)

	decoded, isWritten := decodedRoute(template)
	if !isWritten || decoded == received {
		return []string{received}
	}

	return []string{received, decoded}
}

// decodedRoute writes a contract path in echo's syntax with its texts decoded, a brace of a text being no parameter. It
// is false when Go writes one of the texts otherwise than the template does, which keeps URL.RawPath.
func decodedRoute(template string) (string, bool) {
	var route strings.Builder

	rest := template

	for {
		text, placeholder, hasPlaceholder := strings.Cut(rest, "{")

		// A text with a % that starts no escape has no decoded form: it is matched as received only.
		decoded, err := url.PathUnescape(text)
		if err != nil || (&url.URL{Path: decoded}).EscapedPath() != text {
			return "", false
		}

		route.WriteString(echoTextColon.Replace(decoded))

		if !hasPlaceholder {
			return route.String(), true
		}

		var name string

		name, rest, _ = strings.Cut(placeholder, "}")
		route.WriteString(":" + name)
	}
}

func receivedPath(template string) string { return echoPaths(template)[0] }

// decodedPath is the received one again for a path that needs one route.
func decodedPath(template string) string {
	paths := echoPaths(template)

	return paths[len(paths)-1]
}
