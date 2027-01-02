package echotest_test

import (
	"net/http"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/echotest/generated/calls"
	"github.com/jubasse/seampact/go/echotest/generated/calls/schemas"
	"github.com/labstack/echo/v5"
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
