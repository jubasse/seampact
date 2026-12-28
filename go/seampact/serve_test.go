package seampact

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"strings"
	"testing"
)

const internalErrorBody = `{"title":"Internal error","status":500,"code":"api.internal","nature":"failed"}`

type contextKey struct{}

type nilableError struct{ code string }

func (e *nilableError) Error() string { return "nilable" }

func (e *nilableError) ContractError() ErrorDetail { return ErrorDetail{API: "tasks", Code: e.code} }

type reported struct {
	err     error
	failure Failure
}

// boundary serves one request on updateTask, whose steps it holds, and keeps what is reported.
type boundary struct {
	api       *API
	operation *Operation
	request   Request
	current   func() context.Context
	reports   []reported
}

func newBoundary(t *testing.T, body string) *boundary {
	t.Helper()

	api, update := tasksAPI()
	update.Request = RequestContract{
		Template: "/v1/tasks/{taskId}",
		Path:     []Parameter{{Name: "taskId", Scalar: ScalarNumber}},
		Query:    []Parameter{{Name: "dryRun", Scalar: ScalarBoolean}},
		Headers:  []Parameter{{Name: "x-trace"}},
		Body:     &BodyContract{Media: "application/json", LimitBytes: 64, KeepRaw: true},
	}

	served := &boundary{api: api, operation: update, current: t.Context}
	served.request = Request{
		Method:       http.MethodPatch,
		ReceivedPath: "/v1/tasks/7",
		RawQuery:     "dryRun=true&more=1",
		Header:       jsonHeader("X-Trace", "abc", "Authorization", "Bearer t1"),
		Body:         strings.NewReader(body),
		ReportUnexpected: func(err error, failure Failure) {
			served.reports = append(served.reports, reported{err: err, failure: failure})
		},
	}

	return served
}

func (b *boundary) serve(steps func(x *Exchange) (StoredResponse, error)) Outcome {
	return Serve(b.current, b.api, b.operation, b.request, steps)
}

func (b *boundary) assertInternalError(t *testing.T, outcome Outcome, reports int) {
	t.Helper()

	assertReply(t, outcome.Response, 500, problemHeader, internalErrorBody)

	if len(b.reports) != reports {
		t.Fatalf("got the reports %v, want %d", b.reports, reports)
	}

	for _, each := range b.reports {
		if each.failure.API != "tasks" || each.failure.Operation != "updateTask" {
			t.Errorf("got a report on %+v, want the operation named", each.failure)
		}
	}
}

func unreachedStep(t *testing.T) func(x *Exchange) (StoredResponse, error) {
	t.Helper()

	return func(*Exchange) (StoredResponse, error) {
		t.Error("a step ran")

		return StoredResponse{}, nil
	}
}

func readTask(x *Exchange) (id int64, note string, err error) {
	var issues Issues

	if taskID, isSent := x.Path(&issues).Required("taskId"); isSent {
		id = taskID.Integer(Minimum[int64](1))
	}

	query := x.Query(&issues)
	query.RefuseUnknown("dryRun", "more")

	if dryRun, isSent := query.Optional("dryRun"); isSent {
		dryRun.Boolean()
	}

	if trace, isSent := x.Headers(&issues).Required("x-trace"); isSent {
		trace.Text(MaxLength(3))
	}

	if body, isSent := x.RequiredBody(&issues); isSent {
		if object, isObject := body.Object(); isObject {
			if sent, hasNote := object.Required("note"); hasNote {
				note = sent.Text()
			}
		}
	}

	if issues.Any() {
		return 0, "", x.Invalid(&issues)
	}

	return id, note, nil
}

func TestServe(t *testing.T) {
	served := newBoundary(t, `{"note":"hi"}`)

	outcome := served.serve(func(x *Exchange) (StoredResponse, error) {
		credentials, err := x.RequiredCredentials(staffIdentity)
		if token, _ := credentials.Get("token"); token != "t1" || err != nil {
			t.Errorf("got the token %q and %v", token, err)
		}

		if _, isSent, err := x.Credentials(IdentityContract{}); isSent || err != nil {
			t.Errorf("got %v and %v, want an anonymous caller", isSent, err)
		}

		if raw := string(x.RawBody()); raw != `{"note":"hi"}` {
			t.Errorf("got the raw body %s", raw)
		}

		id, note, err := readTask(x)
		if id != 7 || note != "hi" || err != nil {
			t.Errorf("got %d, %q and %v", id, note, err)
		}

		return x.Reply(Reply{Status: 200, Body: taskPayload{ID: id}})
	})

	assertReply(t, outcome.Response, 200, http.Header{"Content-Type": {"application/json"}}, `{"id":7}`)

	if outcome.Abort || len(served.reports) > 0 {
		t.Errorf("got %+v and the reports %v", outcome, served.reports)
	}
}

func TestServe_RefusesTheRequest(t *testing.T) {
	const invalid = `{"status":400,"code":"api.invalid","nature":"refused","issues":[`

	for _, test := range []struct {
		name, path, header, body string
		status                   int
		want                     string
	}{
		{"another path", "/v1/tasks/7/", "abc", `{}`, 404, `{"error":{"code":"api.notFound","title":null,"params":null}}`},
		{"a body over the limit", "/v1/tasks/7", "abc", `"` + strings.Repeat("a", 64) + `"`, 413, `{"status":413,"code":"api.tooLarge","nature":"refused","limit":64}`},
		{"a malformed body", "/v1/tasks/7", "abc", `{`, 400, invalid + `{"in":"body","pointer":"","rule":"type"}]}`},
		{"no body", "/v1/tasks/7", "abc", ``, 400, invalid + `{"in":"body","pointer":"","rule":"required"}]}`},
		{
			"each part", "/v1/tasks/0", "abcd", `{"note":1}`, 400,
			invalid + `{"in":"path","pointer":"/taskId","rule":"minimum"},{"in":"header","pointer":"/x-trace","rule":"maxLength"},{"in":"body","pointer":"/note","rule":"type"}]}`,
		},
	} {
		t.Run(test.name, func(t *testing.T) {
			served := newBoundary(t, test.body)
			served.request.ReceivedPath = test.path
			served.request.Header.Set("X-Trace", test.header)

			outcome := served.serve(func(x *Exchange) (StoredResponse, error) {
				_, _, err := readTask(x)

				return StoredResponse{Status: 204}, err
			})

			if got := outcome.Response; got.Status != test.status || string(got.Body) != test.want {
				t.Errorf("got %d %s, want %d %s", got.Status, got.Body, test.status, test.want)
			}

			if len(served.reports) > 0 {
				t.Errorf("got the reports %v", served.reports)
			}
		})
	}
}

func TestServe_ReportsWhatTheContractDoesNotDeclare(t *testing.T) {
	var missing *nilableError

	for _, test := range []struct {
		name     string
		steps    func(x *Exchange) (StoredResponse, error)
		want     string
		hasStack bool
	}{
		{"an unknown error", func(*Exchange) (StoredResponse, error) { return StoredResponse{}, errDatabase }, errDatabase.Error(), false},
		{"a hook without an answer", func(*Exchange) (StoredResponse, error) { return StoredResponse{}, Decide(Undecided, nil) }, "neither an answer nor an error", false},
		{"an undeclared status", func(x *Exchange) (StoredResponse, error) { return x.Reply(Reply{Status: 201}) }, "the status 201", false},
		{"a panic", func(*Exchange) (StoredResponse, error) { panic("out of tasks") }, "panic: out of tasks", true},
		{"a panic with a code of the contract", func(*Exchange) (StoredResponse, error) { panic(lockedError{api: "tasks", code: "tasks.locked"}) }, "panic: tasks.locked", true},
		{"a nil pointer to a contract error", func(*Exchange) (StoredResponse, error) { return StoredResponse{}, missing }, "nil pointer", true},
	} {
		t.Run(test.name, func(t *testing.T) {
			served := newBoundary(t, `{}`)
			outcome := served.serve(test.steps)

			served.assertInternalError(t, outcome, 1)

			report := served.reports[0]
			if !strings.Contains(report.err.Error(), test.want) || outcome.Abort {
				t.Errorf("got the error %v and abort %v, want %q", report.err, outcome.Abort, test.want)
			}

			if hasStack := bytes.Contains(report.failure.Stack, []byte("serve_test.go")); hasStack != test.hasStack {
				t.Errorf("got the stack %s", report.failure.Stack)
			}
		})
	}
}

func TestServe_KeepsThePanicsErrorInTheReport(t *testing.T) {
	served := newBoundary(t, `{}`)

	served.assertInternalError(t, served.serve(func(*Exchange) (StoredResponse, error) { panic(errDatabase) }), 1)

	if !errors.Is(served.reports[0].err, errDatabase) {
		t.Errorf("got %v, want the app's own error inside", served.reports[0].err)
	}
}

func TestServe_Abort(t *testing.T) {
	served := newBoundary(t, `{}`)

	outcome := served.serve(func(*Exchange) (StoredResponse, error) { panic(http.ErrAbortHandler) })
	if !outcome.Abort {
		t.Error("got no abort")
	}

	served.assertInternalError(t, outcome, 0)
}

func TestServe_ACancelledContext(t *testing.T) {
	cancelled := func(x *Exchange) (StoredResponse, error) { return StoredResponse{}, x.Context().Err() }

	t.Run("the client is gone", func(t *testing.T) {
		served := newBoundary(t, `{}`)
		ctx, cancel := context.WithCancel(t.Context())
		served.current = func() context.Context { return ctx }

		cancel()
		served.assertInternalError(t, served.serve(cancelled), 0)
	})

	t.Run("a hook cancelled the context it leaves", func(t *testing.T) {
		served := newBoundary(t, `{}`)
		current := t.Context()
		served.current = func() context.Context { return current }

		outcome := served.serve(func(x *Exchange) (StoredResponse, error) {
			ctx, cancel := context.WithCancel(current)
			cancel()

			current = ctx

			return cancelled(x)
		})

		served.assertInternalError(t, outcome, 1)
	})

	for _, test := range []struct {
		name    string
		fail    func(cancelled error) error
		reports int
	}{
		{"wraps it", func(cancelled error) error { return fmt.Errorf("load the task: %w", cancelled) }, 0},
		{"joins two of them", func(cancelled error) error { return errors.Join(cancelled, fmt.Errorf("roll back: %w", cancelled)) }, 0},
		{"fails otherwise", func(error) error { return errDatabase }, 1},
		{"fails otherwise too", func(cancelled error) error { return errors.Join(errDatabase, cancelled) }, 1},
		{"has a hook that answers twice", func(cancelled error) error { return Decide(Allow, cancelled) }, 1},
	} {
		t.Run("the client is gone and the app "+test.name, func(t *testing.T) {
			served := newBoundary(t, `{}`)
			ctx, cancel := context.WithCancel(t.Context())
			served.current = func() context.Context { return ctx }

			cancel()
			served.assertInternalError(t, served.serve(func(*Exchange) (StoredResponse, error) {
				return StoredResponse{}, test.fail(ctx.Err())
			}), test.reports)
		})
	}
}

func TestServe_GivesTheContextAHookLeaves(t *testing.T) {
	served := newBoundary(t, `{}`)
	current := t.Context()
	served.current = func() context.Context { return current }

	served.serve(func(x *Exchange) (StoredResponse, error) {
		current = context.WithValue(current, contextKey{}, "session")

		if value := x.Context().Value(contextKey{}); value != "session" {
			t.Errorf("got %v", value)
		}

		return StoredResponse{Status: 204}, nil
	})
}

// logged gives slog's default logger a buffer until the test ends.
func logged(t *testing.T) *bytes.Buffer {
	t.Helper()

	var buffer bytes.Buffer

	previous := slog.Default()

	slog.SetDefault(slog.New(slog.NewTextHandler(&buffer, nil)))
	t.Cleanup(func() { slog.SetDefault(previous) })

	return &buffer
}

func assertLogged(t *testing.T, log *bytes.Buffer, wanted ...string) {
	t.Helper()

	for _, want := range append(wanted, "api=tasks operation=updateTask") {
		if !strings.Contains(log.String(), want) {
			t.Errorf("got the log %s, want %q", log, want)
		}
	}
}

func TestServe_LogsWithoutTheAppsFunction(t *testing.T) {
	log := logged(t)
	served := newBoundary(t, `{}`)
	served.request.ReportUnexpected = nil

	served.assertInternalError(t, served.serve(func(*Exchange) (StoredResponse, error) { return StoredResponse{}, errDatabase }), 0)
	assertLogged(t, log, "level=ERROR", "hunter2")
}

func TestServe_SurvivesTheAppsFunction(t *testing.T) {
	log := logged(t)
	served := newBoundary(t, `{}`)
	served.request.ReportUnexpected = func(error, Failure) { panic("no sink") }

	served.assertInternalError(t, served.serve(func(*Exchange) (StoredResponse, error) { panic(errDatabase) }), 0)
	assertLogged(t, log, "panic: the database", "no sink")
}

// panickingLog is the slog handler of an app that panics.
type panickingLog struct{ slog.Handler }

func (panickingLog) Enabled(context.Context, slog.Level) bool { return true }

func (panickingLog) Handle(context.Context, slog.Record) error { panic("no disk") }

func loggedByAPanic(t *testing.T) {
	t.Helper()

	previous := slog.Default()

	slog.SetDefault(slog.New(panickingLog{}))
	t.Cleanup(func() { slog.SetDefault(previous) })
}

func TestServe_SurvivesTheAppsLog(t *testing.T) {
	loggedByAPanic(t)

	served := newBoundary(t, `{}`)
	served.request.ReportUnexpected = nil

	served.assertInternalError(t, served.serve(func(*Exchange) (StoredResponse, error) { return StoredResponse{}, errDatabase }), 0)
	served.assertInternalError(t, served.serve(func(*Exchange) (StoredResponse, error) { panic(errDatabase) }), 0)
}

func TestServe_NamesTheDecompressionMiddlewareOnce(t *testing.T) {
	log := logged(t)
	loggedGzip = onceLog{}

	for range 2 {
		served := newBoundary(t, `{}`)
		served.request.Header.Set("Content-Encoding", "gzip")

		outcome := served.serve(unreachedStep(t))
		if outcome.Response.Status != 400 || len(served.reports) > 0 {
			t.Errorf("got %d and the reports %v, want a 400", outcome.Response.Status, served.reports)
		}
	}

	assertLogged(t, log, "level=WARN", "decompression middleware")

	if lines := strings.Count(log.String(), "\n"); lines != 1 {
		t.Errorf("got %d lines for one operation, want 1", lines)
	}
}

func TestRefuseUnchecked(t *testing.T) {
	body := &countingReader{from: strings.NewReader("{}")}
	served := newBoundary(t, "")
	served.request.Body = body

	served.assertInternalError(t, RefuseUnchecked(t.Context(), served.api, served.operation, served.request), 1)

	if !strings.Contains(served.reports[0].err.Error(), "call Check") {
		t.Errorf("got %v, want the missing call named", served.reports[0].err)
	}

	if body.reads > 0 {
		t.Error("the body was read")
	}
}
