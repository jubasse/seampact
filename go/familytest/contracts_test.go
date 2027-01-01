package familytest_test

import (
	"context"
	"encoding/json/v2"
	"net/http"
	"slices"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/seampact"
)

func TestEveryOperationHasItsRouteAndItsErrorFormat(t *testing.T) {
	for _, operation := range calls.Operations() {
		if operation.Method == "" || operation.Request.Template == "" || operation.ErrorFormat == nil {
			t.Errorf("operation %q is not whole", operation.ID)
		}
	}
}

func generatedOperation(t *testing.T, id string) *seampact.Operation {
	t.Helper()

	return operationNamed(t, calls.Operations(), id)
}

// operationNamed is the operation id among those of one generated package.
func operationNamed(t *testing.T, operations []*seampact.Operation, id string) *seampact.Operation {
	t.Helper()

	position := slices.IndexFunc(operations, func(each *seampact.Operation) bool { return each.ID == id })
	if position < 0 {
		t.Fatalf("no operation %q is generated", id)
	}

	return operations[position]
}

// refusingStore answers every claim with its state, as a store that already holds the key.
type refusingStore struct{ state seampact.IdempotencyState }

func (s refusingStore) Begin(context.Context, seampact.IdempotencyClaim) (seampact.IdempotencyBegin, error) {
	return seampact.IdempotencyBegin{State: s.state}, nil
}

func (s refusingStore) Complete(context.Context, seampact.ClaimID, seampact.StoredResponse) error {
	return nil
}

func (s refusingStore) Abandon(context.Context, seampact.ClaimID) error { return nil }

type boundaryRefusal struct {
	operation string
	path      string
	headers   map[string]string
	body      string
	// steps run once the request is read, nil for a request refused before.
	steps func(x *seampact.Exchange) (seampact.StoredResponse, error)
	// middleware is the status the app's middleware refused with, 0 for a refusal of the boundary itself.
	middleware int
	status     int
	code       string
}

func claimedAs(state seampact.IdempotencyState) func(x *seampact.Exchange) (seampact.StoredResponse, error) {
	return func(x *seampact.Exchange) (seampact.StoredResponse, error) {
		reply, _, err := x.Claim(refusingStore{state}, seampact.Caller{Identity: "user", Principal: "account-1"})

		return reply, err
	}
}

func versionSent(x *seampact.Exchange) (seampact.StoredResponse, error) {
	_, err := x.SentVersion()

	return seampact.StoredResponse{}, err
}

func answeredRefusal(t *testing.T, refusal boundaryRefusal) seampact.StoredResponse {
	t.Helper()

	operation := generatedOperation(t, refusal.operation)
	api := &seampact.API{
		ID:            "tasks",
		ErrorFormat:   operation.ErrorFormat,
		InternalError: &seampact.ErrorContract{Code: "api.internal", Status: http.StatusInternalServerError, Nature: "internal"},
		Operations:    []*seampact.Operation{operation},
	}
	header := http.Header{}

	for name, value := range refusal.headers {
		header.Set(name, value)
	}

	request := seampact.Request{
		Method:       operation.Method,
		ReceivedPath: refusal.path,
		Header:       header,
		ReportUnexpected: func(err error, _ seampact.Failure) {
			t.Errorf("unexpected error: %v", err)
		},
	}

	if refusal.body != "" {
		request.ContentLength = int64(len(refusal.body))
		request.Body = strings.NewReader(refusal.body)
	}

	if refusal.middleware != 0 {
		refused := seampact.MiddlewareRefusal{Status: refusal.middleware, RetryAfter: "1"}

		reply, isRendered := api.RenderRefusal(t.Context(), request, refused)
		if !isRendered {
			t.Fatalf("the middleware's %d is not rendered", refusal.middleware)
		}

		return reply
	}

	outcome := seampact.Serve(func() context.Context { return t.Context() }, api, operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) {
			if refusal.steps == nil {
				t.Error("the request was read")

				return x.Reply(seampact.Reply{Status: http.StatusOK})
			}

			return refusal.steps(x)
		})

	return outcome.Response
}

// Each role answers the status and the code the shared server cases expect of it.
func TestTheBoundaryRefusesWithTheCodeOfEachRole(t *testing.T) {
	const (
		tasks = "/api/v1/channels/10000000-0000-4000-8000-000000000001/tasks"
		draft = "/api/v1/me/drafts/10000000-0000-4000-8000-000000000001"
	)

	jsonBody := map[string]string{
		"Content-Type":    "application/json",
		"Idempotency-Key": "30000000-0000-4000-8000-000000000001",
	}
	for role, refusal := range map[seampact.RefusalRole]boundaryRefusal{
		seampact.RefusalPayloadTooLarge: {
			operation: "createTask", path: tasks, headers: jsonBody, body: strings.Repeat("a", 1_100_000),
			status: http.StatusRequestEntityTooLarge, code: "api.payload_too_large",
		},
		seampact.RefusalUnsupportedMediaType: {
			operation: "createTask", path: tasks, headers: map[string]string{"Content-Type": "text/plain"}, body: "title",
			status: http.StatusUnsupportedMediaType, code: "api.unsupported_media_type",
		},
		seampact.RefusalSchemaInvalid: {
			operation: "createTask", path: tasks, headers: jsonBody, body: "{}",
			steps: func(x *seampact.Exchange) (seampact.StoredResponse, error) {
				var issues seampact.Issues

				calls.ReadCreateTaskInput(x, &issues)

				return seampact.StoredResponse{}, x.Invalid(&issues)
			},
			status: http.StatusBadRequest, code: "api.schema_invalid",
		},
		seampact.RefusalUnauthenticated: {
			operation: "createTask", path: tasks, middleware: http.StatusUnauthorized,
			status: http.StatusUnauthorized, code: "api.unauthenticated",
		},
		seampact.RefusalForbidden: {
			operation: "createTask", path: tasks, middleware: http.StatusForbidden,
			status: http.StatusForbidden, code: "api.forbidden",
		},
		seampact.RefusalRateLimited: {
			operation: "createTask", path: tasks, middleware: http.StatusTooManyRequests,
			status: http.StatusTooManyRequests, code: "api.rate_limited",
		},
		seampact.RefusalCSRFInvalid: {
			operation: "createTask", path: tasks, body: "{}",
			headers: map[string]string{"Content-Type": "application/json", "Cookie": "__Host-session=abc"},
			steps: func(x *seampact.Exchange) (seampact.StoredResponse, error) {
				_, err := x.RequiredCredentials(calls.CreateTaskIdentity())

				return seampact.StoredResponse{}, err
			},
			status: http.StatusForbidden, code: "api.csrf_invalid",
		},
		seampact.RefusalIdempotencyInProgress: {
			operation: "createTask", path: tasks, headers: jsonBody, body: "{}",
			steps:  claimedAs(seampact.IdempotencyRunning),
			status: http.StatusConflict, code: "api.idempotency_in_progress",
		},
		seampact.RefusalIdempotencyKeyReused: {
			operation: "createTask", path: tasks, headers: jsonBody, body: "{}",
			steps:  claimedAs(seampact.IdempotencyMismatch),
			status: http.StatusUnprocessableEntity, code: "api.idempotency_key_reused",
		},
		seampact.RefusalPreconditionRequired: {
			operation: "deleteDraft", path: draft, steps: versionSent,
			status: http.StatusPreconditionRequired, code: "api.precondition_required",
		},
		seampact.RefusalPreconditionFailed: {
			operation: "deleteDraft", path: draft, headers: map[string]string{"If-Match": "7"}, steps: versionSent,
			status: http.StatusPreconditionFailed, code: "api.precondition_failed",
		},
	} {
		reply := answeredRefusal(t, refusal)

		t.Run(string(role), func(t *testing.T) { assertReplyCode(t, reply, refusal.status, refusal.code) })
	}
}

func assertReplyCode(t *testing.T, reply seampact.StoredResponse, status int, code string) {
	t.Helper()

	var body struct {
		Code   string `json:"code"`
		Status int    `json:"status"`
	}

	if err := json.Unmarshal(reply.Body, &body); err != nil {
		t.Errorf("the body %q is not JSON: %v", reply.Body, err)
	}

	if reply.Status != status || body.Status != status || body.Code != code {
		t.Errorf("got %d %s, want %d with the code %s", reply.Status, reply.Body, status, code)
	}
}

func TestTheGeneratedAPIAnswersAnUnknownPathWithItsNotFoundCode(t *testing.T) {
	request := seampact.Request{Method: http.MethodGet, ReceivedPath: "/api/v1/nowhere", Header: http.Header{}}

	outcome := seampact.Serve(t.Context, calls.API(), generatedOperation(t, "health"), request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) {
			t.Error("the request was read")

			return x.Reply(seampact.Reply{Status: http.StatusOK})
		})

	assertReplyCode(t, outcome.Response, http.StatusNotFound, "api.not_found")

	if err := calls.API().CheckRoutes([]seampact.FrameworkRoute{{Method: http.MethodGet, Path: "/api/v1/own"}}); err == nil {
		t.Error("a route of the app under a base path is not refused")
	}
}

// The reference contract has no two routes of one method that overlap, so getTask takes the method of getTasksBatch.
func TestAnOverlappingPathIsServedByTheMoreSpecificRoute(t *testing.T) {
	const batch = "/api/v1/channels/10000000-0000-4000-8000-000000000001/tasks/batch"

	api := *calls.API()
	api.Operations = slices.Clone(api.Operations)

	for position, operation := range api.Operations {
		if operation.ID == "getTask" {
			overlapping := *operation
			overlapping.Method = http.MethodPost
			api.Operations[position] = &overlapping
		}
	}

	var served string

	request := seampact.Request{
		Method:       http.MethodPost,
		ReceivedPath: batch,
		Header:       http.Header{},
		// Neither route has a code for a 403, so the report names the one that was taken.
		ReportUnexpected: func(_ error, failure seampact.Failure) { served = failure.Operation },
	}

	if _, isRendered := api.RenderRefusal(t.Context(), request, seampact.MiddlewareRefusal{Status: http.StatusForbidden}); !isRendered {
		t.Fatalf("no operation serves %s", batch)
	}

	if served != "getTasksBatch" {
		t.Errorf("the path %s is served by %q, want getTasksBatch", batch, served)
	}
}
