// Package seampactecho runs a generated api on echo v5.
package seampactecho

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"sync/atomic"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

const routeNamePrefix = "seampact."

var errAlreadyWritten = errors.New("a hook or a middleware already wrote the response: the contract's reply was dropped")

// Boundary is one api on echo. For generated code.
type Boundary struct {
	api      *seampact.API
	routes   []Route
	settings Settings
	checked  atomic.Bool
}

// New builds the boundary.
func New(api *seampact.API, routes []Route, settings Settings) *Boundary {
	return &Boundary{api: api, routes: routes, settings: settings}
}

// Register adds one echo route per operation, and HEAD beside each GET.
func (b *Boundary) Register(router Router) error {
	var problems []error

	for _, route := range b.routes {
		problems = append(problems, b.addOperation(router, route)...)
	}

	return errors.Join(problems...)
}

func (b *Boundary) addOperation(router Router, route Route) []error {
	var problems []error

	operation := route.Operation
	handler := b.handler(route)
	middleware := b.middlewareOf(operation.ID)

	for _, path := range echoPaths(operation.Request.Template) {
		for _, method := range methodsOf(operation) {
			_, err := router.AddRoute(echo.Route{
				Method:      method,
				Path:        path,
				Name:        routeNamePrefix + b.api.ID + "." + operation.ID,
				Handler:     handler,
				Middlewares: middleware,
			})
			if err != nil {
				problems = append(problems, fmt.Errorf("api %q: operation %q: %w", b.api.ID, operation.ID, err))
			}
		}
	}

	return problems
}

func (b *Boundary) middlewareOf(operation string) []echo.MiddlewareFunc {
	if b.settings.Middleware == nil {
		return nil
	}

	return b.settings.Middleware(operation)
}

func (b *Boundary) handler(route Route) echo.HandlerFunc {
	return func(c *echo.Context) error {
		// The one the request came in with: a hook may cancel the context it leaves.
		received := c.Request().Context()
		writer := c.Response()
		wasCommitted := isCommitted(writer)
		recording := &recorder{ResponseWriter: writer}

		c.SetResponse(recording)
		defer c.SetResponse(writer)

		request := b.requestOf(c)
		outcome := b.serve(c, route, request)

		if outcome.Abort {
			panic(http.ErrAbortHandler)
		}

		if wasCommitted || recording.wrote || isCommitted(writer) {
			request.Report(received, errAlreadyWritten, seampact.Failure{API: b.api.ID, Operation: route.Operation.ID})

			return nil
		}

		writeReply(writer, outcome.Response)

		return nil
	}
}

func (b *Boundary) serve(c *echo.Context, route Route, request seampact.Request) seampact.Outcome {
	current := func() context.Context { return c.Request().Context() }

	if !b.checked.Load() {
		return seampact.RefuseUnchecked(current(), b.api, route.Operation, request)
	}

	return seampact.Serve(current, b.api, route.Operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) { return route.Steps(c, x) })
}

func (b *Boundary) requestOf(c *echo.Context) seampact.Request {
	received := c.Request()
	request := seampact.Request{
		Method:           received.Method,
		ReceivedPath:     seampact.ReceivedPath(received.URL),
		RawQuery:         received.URL.RawQuery,
		Header:           received.Header,
		ContentLength:    received.ContentLength,
		TransferEncoding: received.TransferEncoding,
		Body:             received.Body,
		TooLarge:         func(err error) bool { return statusOf(err) == http.StatusRequestEntityTooLarge },
	}

	// Left nil, the core logs the error itself.
	if report := b.settings.OnUnexpectedError; report != nil {
		request.ReportUnexpected = func(err error, failure seampact.Failure) { report(c, err, failure) }
	}

	return request
}

// statusOf reads the status of an echo error, 0 when it has none.
func statusOf(err error) int {
	var coder echo.HTTPStatusCoder // not an error type, so errors.AsType refuses it
	if !errors.As(err, &coder) {
		return 0
	}

	return coder.StatusCode()
}
