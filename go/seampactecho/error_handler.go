package seampactecho

import (
	"errors"
	"net/http"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

const headerRetryAfter = "Retry-After"

// ErrorHandler gives the api's format to the 404 and the 405 of the router, and to a 401, a 403 or a 429 of the app's
// middleware. next answers every other error; nil is echo's own.
func (b *Boundary) ErrorHandler(next echo.HTTPErrorHandler) echo.HTTPErrorHandler {
	if next == nil {
		next = echo.DefaultHTTPErrorHandler(false)
	}

	return func(c *echo.Context, err error) {
		if isCommitted(c.Response()) {
			next(c, err)
			return
		}

		reply, isOfTheAPI := b.replyTo(c, err)
		if !isOfTheAPI {
			next(c, err)
			return
		}

		writeReply(c.Response(), reply)
	}
}

func (b *Boundary) replyTo(c *echo.Context, err error) (seampact.StoredResponse, bool) {
	status := statusOf(err)

	if status == http.StatusNotFound || status == http.StatusMethodNotAllowed {
		path := seampact.ReceivedPath(c.Request().URL)
		if !isUnserved(c.RouteInfo()) || !checkedApis.On(c.Echo()).Answers(b.api, path) {
			return seampact.StoredResponse{}, false
		}

		return b.api.RenderNotFound(), true
	}

	return b.api.RenderRefusal(c.Request().Context(), b.requestOf(c), seampact.MiddlewareRefusal{
		Status: status, RetryAfter: c.Response().Header().Get(headerRetryAfter), Cause: err,
	})
}

// isUnserved tells the router's own 404 or 405, which has no path, and the 404 route of a seampact api.
func isUnserved(route echo.RouteInfo) bool {
	return route.Path == "" || route.Method == echo.RouteNotFound && isOfSeampact(route)
}

// statusOf reads the status of an echo error, 0 when it has none.
func statusOf(err error) int {
	var coder echo.HTTPStatusCoder // not an error type, so errors.AsType refuses it
	if !errors.As(err, &coder) {
		return 0
	}

	return coder.StatusCode()
}
