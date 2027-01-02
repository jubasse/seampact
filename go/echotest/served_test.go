package echotest_test

import (
	"context"
	"net/http"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/echotest/generated/calls"
	"github.com/jubasse/seampact/go/echotest/generated/calls/schemas"
	"github.com/labstack/echo/v5"
	"github.com/labstack/echo/v5/middleware"
)

func TestACreatedTaskIsA201AndItsRetryTheSameReplyWithOneHandlerCall(t *testing.T) {
	probe := &app{}
	server := probe.serve(t)

	first := post(t, server, createTaskPath, createHeaders(), createTaskBody)
	retry := post(t, server, createTaskPath, createHeaders(), createTaskBody)

	if first.status != http.StatusCreated {
		t.Fatalf("first: %d %s", first.status, first.body)
	}

	if retry.status != first.status || retry.body != first.body {
		t.Errorf("retry: %d %s, first: %d %s", retry.status, retry.body, first.status, first.body)
	}

	if retried, sent := retry.header.Get("Location"), first.header.Get("Location"); retried != sent || sent == "" {
		t.Errorf("Location of the retry %q, of the first %q", retried, sent)
	}

	if handlerCalls := probe.createCalls.Load(); handlerCalls != 1 {
		t.Errorf("%d handler calls", handlerCalls)
	}
}

func TestEveryIssueOfABadRequestIsInOneReply(t *testing.T) {
	probe := &app{}
	server := probe.serve(t)

	headers := createHeaders()
	headers.Del("Idempotency-Key")

	got := post(t, server, createTaskPath+"?unknown=1", headers, `{"title":"","effort":-1,"extra":true}`)

	issues := `"issues":[` +
		`{"pointer":"/unknown","rule":"unknownKeys"},` +
		`{"pointer":"/idempotency-key","rule":"required"},` +
		`{"pointer":"/title","rule":"minLength"},` +
		`{"pointer":"/effort","rule":"minimum"},` +
		`{"pointer":"/extra","rule":"unknownKeys"}]`

	if got.status != http.StatusBadRequest || !strings.Contains(got.body, issues) {
		t.Errorf("%d %s", got.status, got.body)
	}

	if handlerCalls := probe.createCalls.Load(); handlerCalls != 0 {
		t.Errorf("%d handler calls", handlerCalls)
	}
}

func TestAHooksRefusalIsTheApis401(t *testing.T) {
	probe := &app{authenticate: func(*echo.Context) (*schemas.UserPrincipal, error) {
		return nil, calls.APIUnauthenticatedError{}
	}}
	server := probe.serve(t)

	got := post(t, server, createTaskPath, createHeaders(), createTaskBody)

	refusal := `{"type":"api.unauthenticated","status":401,"code":"api.unauthenticated","nature":"refused"}`

	if got.status != http.StatusUnauthorized || got.body != refusal {
		t.Errorf("%d %s", got.status, got.body)
	}

	if handlerCalls := probe.createCalls.Load(); handlerCalls != 0 {
		t.Errorf("%d handler calls", handlerCalls)
	}
}

func TestAGzipBodyIsReadAndRefusedBehindDecompress(t *testing.T) {
	headers := createHeaders()
	headers.Set("Content-Encoding", "gzip")

	probe := &app{}
	got := post(t, probe.serve(t), createTaskPath, headers, gzipped(t, createTaskBody))

	if got.status != http.StatusCreated || !strings.Contains(got.body, `"title":"water the plants"`) {
		t.Errorf("read: %d %s", got.status, got.body)
	}

	// Decompress of echo leaves Content-Encoding in place: the boundary is given plain text that says it is gzip.
	probe = &app{}
	got = post(t, probe.serve(t, middleware.Decompress()), createTaskPath, headers, gzipped(t, createTaskBody))

	refusal := `{"type":"api.schema_invalid","status":400,"code":"api.schema_invalid","nature":"refused",` +
		`"issues":[{"pointer":"","rule":"type"}]}`

	if got.status != http.StatusBadRequest || got.body != refusal || probe.createCalls.Load() != 0 {
		t.Errorf("behind Decompress: %d %s, %d handler calls", got.status, got.body, probe.createCalls.Load())
	}
}

// contextKey names a value that the app puts in the context of a request.
type contextKey string

const (
	putByMiddleware contextKey = "middleware"
	putByHook       contextKey = "hook"
)

// putInContext adds a value to the context that the request of c holds from now on.
func putInContext(c *echo.Context, key contextKey) {
	ctx := context.WithValue(c.Request().Context(), key, "put by the "+string(key))
	c.SetRequest(c.Request().WithContext(ctx))
}

func TestAValueOfAMiddlewareAndOneOfAHookReachTheHandler(t *testing.T) {
	var fromMiddleware, fromHook any

	probe := &app{
		authenticate: func(c *echo.Context) (*schemas.UserPrincipal, error) {
			putInContext(c, putByHook)
			return &schemas.UserPrincipal{UserID: userID}, nil
		},
		create: func(ctx context.Context, _ calls.CreateTaskInput) {
			fromMiddleware, fromHook = ctx.Value(putByMiddleware), ctx.Value(putByHook)
		},
	}

	middlewarePuts := func(next echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			putInContext(c, putByMiddleware)
			return next(c)
		}
	}

	got := post(t, probe.serve(t, middlewarePuts), createTaskPath, createHeaders(), createTaskBody)

	if got.status != http.StatusCreated {
		t.Fatalf("%d %s", got.status, got.body)
	}

	if fromMiddleware != "put by the middleware" || fromHook != "put by the hook" {
		t.Errorf("the handler read %v and %v", fromMiddleware, fromHook)
	}
}
