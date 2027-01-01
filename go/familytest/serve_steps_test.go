package familytest_test

import (
	"bytes"
	"context"
	"errors"
	"maps"
	"net/http"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

// scriptedHandlers answers createTask as its test says, and keeps what the handler received.
type scriptedHandlers struct {
	app

	createTask func() (calls.CreateTaskResult, error)

	received []calls.CreateTaskInput
	contexts []context.Context
}

func (h *scriptedHandlers) CreateTask(ctx context.Context, in calls.CreateTaskInput) (calls.CreateTaskResult, error) {
	h.received = append(h.received, in)
	h.contexts = append(h.contexts, ctx)

	return h.createTask()
}

// servedOperation is a generated function that serves one operation.
type servedOperation func(
	c *http.Request, x *seampact.Exchange, handlers calls.Handlers, hooks calls.Hooks,
	store seampact.IdempotencyStore, rules calls.InputRules,
) (seampact.StoredResponse, error)

// served is what the app gives to serve a request.
type served struct {
	handlers calls.Handlers
	hooks    calls.Hooks
	store    *claimStore
	rules    calls.InputRules
}

func (s served) reply(t *testing.T, sent accessRequest, serve servedOperation) (seampact.StoredResponse, []error) {
	t.Helper()

	return servedReply(t, sent, func(c *http.Request, x *seampact.Exchange) (seampact.StoredResponse, error) {
		return serve(c, x, s.handlers, s.hooks, s.store, s.rules)
	})
}

func shippedTask() schemas.Task {
	return schemas.Task{
		TaskID: taskID, Title: "Ship", State: schemas.TaskStateOpen, Version: 1,
		CreatedAt: time.Date(2027, time.January, 1, 0, 0, 0, 0, time.UTC),
	}
}

const (
	shippedTaskBody = `{"data":{"taskId":"` + taskID + `","title":"Ship","state":"open","version":1,"createdAt":"2027-01-01T00:00:00Z"}}`
	shippedTaskPath = tasksPath + "/" + taskID
)

func createsTheTask() (calls.CreateTaskResult, error) {
	return calls.CreateTaskResponse201{Body: shippedTask(), Location: shippedTaskPath}, nil
}

func answers(result calls.CreateTaskResult, err error) func() (calls.CreateTaskResult, error) {
	return func() (calls.CreateTaskResult, error) { return result, err }
}

// servedCreation is the answer to a createTask whose handler answers as said.
func servedCreation(t *testing.T, createTask func() (calls.CreateTaskResult, error)) (seampact.StoredResponse, []error) {
	t.Helper()

	app := served{handlers: &scriptedHandlers{createTask: createTask}, hooks: &scriptedHooks{}, store: &claimStore{}}

	return app.reply(t, writeRequest("createTask", tasksPath, shipTask), calls.ServeCreateTask)
}

func assertReports(t *testing.T, unexpected []error, want int) {
	t.Helper()

	if len(unexpected) != want {
		t.Errorf("the app gets the reports %v, want %d", unexpected, want)
	}
}

func TestASuccessOfAHandlerIsTheReply(t *testing.T) {
	reply, unexpected := servedCreation(t, createsTheTask)

	assertReports(t, unexpected, 0)

	if reply.Status != http.StatusCreated || string(reply.Body) != shippedTaskBody {
		t.Errorf("the answer is %d %s, want 201 %s", reply.Status, reply.Body, shippedTaskBody)
	}

	if location := reply.Header.Get("Location"); location != shippedTaskPath {
		t.Errorf("the Location is %q, want %q", location, shippedTaskPath)
	}
}

func TestAHandlerAnswersTheErrorsOfItsOperationAlone(t *testing.T) {
	const secret = "the password of the store"

	t.Run("one it declares", func(t *testing.T) {
		reply, unexpected := servedCreation(t, answers(nil, calls.APINotFoundError{}))

		assertReplyCode(t, reply, http.StatusNotFound, "api.not_found")
		assertReports(t, unexpected, 0)
	})

	others := map[string]error{
		"one of another operation": calls.StateConflictError{},
		"one of no contract":       errors.New(secret),
	}

	for name, answer := range others {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedCreation(t, answers(nil, answer))

			assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
			assertReports(t, unexpected, 1)

			if bytes.Contains(reply.Body, []byte(secret)) || bytes.Contains(reply.Body, []byte("state.conflict")) {
				t.Errorf("the client reads the error of the handler: %s", reply.Body)
			}

			if len(unexpected) == 1 && !errors.Is(unexpected[0], answer) {
				t.Errorf("the app gets the report %v, want %v", unexpected[0], answer)
			}
		})
	}
}

func TestAResultTheContractDoesNotAllowIsUnexpected(t *testing.T) {
	var missing *calls.CreateTaskResponse201

	unknown := shippedTask()
	unknown.State = "lost"

	results := map[string]struct {
		result calls.CreateTaskResult
		report string
	}{
		"none":            {nil, `operation "createTask" returned a nil result`},
		"a nil pointer":   {missing, `operation "createTask" returned a nil result`},
		"an invalid body": {calls.CreateTaskResponse201{Body: unknown, Location: shippedTaskPath}, "createTask at #/state"},
	}

	for name, test := range results {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedCreation(t, answers(test.result, nil))

			assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
			assertReports(t, unexpected, 1)

			if report := errors.Join(unexpected...).Error(); !strings.Contains(report, test.report) {
				t.Errorf("the report is %q, want one with %q", report, test.report)
			}
		})
	}
}

func TestARefusedRequestNeverReachesItsHandler(t *testing.T) {
	refused := denies[seampact.Decision](calls.APIForbiddenError{})

	requests := map[string]struct {
		body   string
		hooks  *scriptedHooks
		rules  calls.CreateTaskInputRules
		status int
		code   string
	}{
		"by its access": {shipTask, &scriptedHooks{decideRoles: refused}, calls.CreateTaskInputRules{}, http.StatusForbidden, "api.forbidden"},
		"by its checks": {`{}`, &scriptedHooks{}, calls.CreateTaskInputRules{}, http.StatusBadRequest, "api.schema_invalid"},
		"by a rule of the app": {
			shipTask, &scriptedHooks{},
			calls.CreateTaskInputRules{Body: refuses[schemas.CreateTask]("app.title", "/title")},
			http.StatusBadRequest, "api.schema_invalid",
		},
	}

	for name, test := range requests {
		t.Run(name, func(t *testing.T) {
			handlers := &scriptedHandlers{createTask: createsTheTask}
			app := served{handlers, test.hooks, &claimStore{}, calls.InputRules{CreateTask: test.rules}}

			reply, unexpected := app.reply(t, writeRequest("createTask", tasksPath, test.body), calls.ServeCreateTask)

			assertReplyCode(t, reply, test.status, test.code)
			assertReports(t, unexpected, 0)
			assertHandled(t, handlers, 0)
		})
	}
}

func assertHandled(t *testing.T, handlers *scriptedHandlers, want int) {
	t.Helper()

	if got := len(handlers.received); got != want {
		t.Errorf("the handler runs %d times, want %d", got, want)
	}
}

func TestAReplayIsTheFirstReplyWithoutTheHandler(t *testing.T) {
	handlers := &scriptedHandlers{createTask: createsTheTask}
	app := served{handlers: handlers, hooks: &scriptedHooks{}, store: &claimStore{}}
	sent := writeRequest("createTask", tasksPath, shipTask)

	first, _ := app.reply(t, sent, calls.ServeCreateTask)

	app.rules.CreateTask.Body = neverAsked[schemas.CreateTask](t)

	replay, unexpected := app.reply(t, sent, calls.ServeCreateTask)

	assertReports(t, unexpected, 0)
	assertHandled(t, handlers, 1)

	if replay.Status != first.Status || !bytes.Equal(replay.Body, first.Body) || len(first.Body) == 0 {
		t.Errorf("the replay is %d %s, want %d %s", replay.Status, replay.Body, first.Status, first.Body)
	}

	headers := replay.Header.Clone()
	headers.Del("Idempotency-Replayed")

	if !maps.EqualFunc(headers, first.Header, func(got, want []string) bool { return strings.Join(got, "\n") == strings.Join(want, "\n") }) {
		t.Errorf("the headers of the replay are %v, want those of the first reply, %v", headers, first.Header)
	}
}

func TestAKeyUsedForAnotherBodyNeverReachesTheHandler(t *testing.T) {
	handlers := &scriptedHandlers{createTask: createsTheTask}
	app := served{handlers: handlers, hooks: &scriptedHooks{}, store: &claimStore{}}

	app.reply(t, writeRequest("createTask", tasksPath, shipTask), calls.ServeCreateTask)

	reused, unexpected := app.reply(t, writeRequest("createTask", tasksPath, `{"title":"Sink"}`), calls.ServeCreateTask)

	assertReplyCode(t, reused, http.StatusUnprocessableEntity, "api.idempotency_key_reused")
	assertReports(t, unexpected, 0)
	assertHandled(t, handlers, 1)
}

func TestAHandlerReceivesTheCheckedInputAndItsCaller(t *testing.T) {
	handlers := &scriptedHandlers{createTask: createsTheTask}
	app := served{handlers: handlers, hooks: &scriptedHooks{}, store: &claimStore{}}

	app.reply(t, writeRequest("createTask", tasksPath, `{"title":"Ship","effort":3}`), calls.ServeCreateTask)
	assertHandled(t, handlers, 1)

	input := handlers.received[0]

	if input.Path.ChannelID != channelID || input.Headers.IdempotencyKey != "key-1" {
		t.Errorf("the handler gets the channel %q and the key %q", input.Path.ChannelID, input.Headers.IdempotencyKey)
	}

	if input.Body.Title != "Ship" || input.Body.Effort != seampact.Some(int64(3)) {
		t.Errorf("the handler gets the body %+v", input.Body)
	}

	if input.Principal.UserID != userID {
		t.Errorf("the handler gets the caller %q, want %q", input.Principal.UserID, userID)
	}

	if input.Scopes.Channel.ID != channelID || input.Scopes.Channel.Value != "the channel" {
		t.Errorf("the handler gets the channel %q with %v", input.Scopes.Channel.ID, input.Scopes.Channel.Value)
	}
}

// contextHooks gives the request the context replaced, as a middleware of the framework does.
type contextHooks struct {
	scriptedHooks

	replaced func(ctx context.Context) context.Context
}

func (h *contextHooks) AuthenticateUser(
	c *http.Request, req calls.AuthenticateUserRequest,
) (*schemas.UserPrincipal, error) {
	*c = *c.WithContext(h.replaced(c.Context()))

	return h.scriptedHooks.AuthenticateUser(c, req)
}

func TestAHandlerRunsInTheContextTheHooksLeave(t *testing.T) {
	type traceKey struct{}

	handlers := &scriptedHandlers{createTask: createsTheTask}
	hooks := &contextHooks{replaced: func(ctx context.Context) context.Context {
		return context.WithValue(ctx, traceKey{}, "trace-1")
	}}

	app := served{handlers: handlers, hooks: hooks, store: &claimStore{}}

	app.reply(t, writeRequest("createTask", tasksPath, shipTask), calls.ServeCreateTask)
	assertHandled(t, handlers, 1)

	if trace := handlers.contexts[0].Value(traceKey{}); trace != "trace-1" {
		t.Errorf("the handler gets the trace %v, want trace-1", trace)
	}
}

func TestAHandlerNeverRunsInAnEndedContext(t *testing.T) {
	handlers := &scriptedHandlers{createTask: createsTheTask}
	store := &claimStore{}
	hooks := &contextHooks{replaced: func(ctx context.Context) context.Context {
		ended, end := context.WithDeadline(ctx, time.Unix(0, 0))
		end()

		return ended
	}}

	app := served{handlers: handlers, hooks: hooks, store: store}

	reply, unexpected := app.reply(t, writeRequest("createTask", tasksPath, shipTask), calls.ServeCreateTask)

	assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
	assertReports(t, unexpected, 1)
	assertHandled(t, handlers, 0)
	// A retry runs: nothing was done under this key.
	assertStoreCalls(t, store, "begin", "abandon")

	if !errors.Is(errors.Join(unexpected...), context.DeadlineExceeded) {
		t.Errorf("the report is %v, want the deadline", unexpected)
	}
}

const (
	preferencesPath = "/api/v1/me/preferences"
	guestCache      = "public, max-age=60"
	callerCache     = "private, max-age=60"
	credentialsVary = "Authorization, Cookie"
)

// cachedHandlers answers the operations with a cache, with the error and the header a test sets.
type cachedHandlers struct {
	app

	preferencesError error
	channelVary      *string
}

func (h cachedHandlers) GetPreferences(context.Context, calls.GetPreferencesInput) (calls.GetPreferencesResult, error) {
	if h.preferencesError != nil {
		return nil, h.preferencesError
	}

	return calls.GetPreferencesResponse200{Body: schemas.Preferences{Locale: "en"}}, nil
}

func (h cachedHandlers) GetChannel(context.Context, calls.GetChannelInput) (calls.GetChannelResult, error) {
	channel := schemas.Channel{ChannelID: userID, Name: "General"}

	return calls.GetChannelResponse200{Body: channel, Vary: h.channelVary}, nil
}

func (cachedHandlers) ListChannels(context.Context, calls.ListChannelsInput) (calls.ListChannelsResult, error) {
	return calls.ListChannelsResponse200{Body: []schemas.Channel{{ChannelID: channelID, Name: "General"}}}, nil
}

func (cachedHandlers) GetDraft(context.Context, calls.GetDraftInput) (calls.GetDraftResult, error) {
	return calls.GetDraftResponse200{Body: schemas.Key{Name: "draft", Secret: "hidden"}}, nil
}

func (cachedHandlers) Health(context.Context, calls.HealthInput) (calls.HealthResult, error) {
	return calls.HealthResponse200{Body: schemas.Health{Status: "ok"}}, nil
}

// assertCacheHeaders compares every line of both headers; an empty text wants no such header.
func assertCacheHeaders(t *testing.T, reply seampact.StoredResponse, cacheControl, vary string) {
	t.Helper()

	for name, want := range map[string]string{"Cache-Control": cacheControl, "Vary": vary} {
		var lines []string
		if want != "" {
			lines = []string{want}
		}

		if got := reply.Header.Values(name); !slices.Equal(got, lines) {
			t.Errorf("the lines of %s are %q, want %q", name, got, lines)
		}
	}
}

func TestACacheAnswersTheDirectiveOfItsCaller(t *testing.T) {
	const channelsPath = "/api/v1/channels"

	requests := map[string]struct {
		operation    string
		path         string
		headers      map[string]string
		serve        servedOperation
		cacheControl string
		vary         string
	}{
		"a guest":                        {"getPreferences", preferencesPath, nil, calls.ServeGetPreferences, guestCache, credentialsVary},
		"an identified caller":           {"getPreferences", preferencesPath, bearer(), calls.ServeGetPreferences, callerCache, credentialsVary},
		"a guest without one":            {"listChannels", channelsPath, nil, calls.ServeListChannels, "", credentialsVary},
		"the caller beside such a guest": {"listChannels", channelsPath, bearer(), calls.ServeListChannels, callerCache, credentialsVary},
		"a caller without one":           {"getChannel", channelsPath + "/" + userID, bearer(), calls.ServeGetChannel, "", credentialsVary},
		"a caller who is always known":   {"getDraft", "/api/v1/me/drafts/" + taskID, bearer(), calls.ServeGetDraft, callerCache, ""},
		"a caller of a public operation": {"health", "/api/v1/health", nil, calls.ServeHealth, guestCache, ""},
	}

	for name, test := range requests {
		t.Run(name, func(t *testing.T) {
			app := served{handlers: cachedHandlers{}, hooks: &scriptedHooks{}, store: &claimStore{}}
			sent := accessRequest{operation: test.operation, path: test.path, headers: test.headers}

			reply, unexpected := app.reply(t, sent, test.serve)

			assertReports(t, unexpected, 0)
			assertCacheHeaders(t, reply, test.cacheControl, test.vary)

			if reply.Status != http.StatusOK {
				t.Errorf("the answer is %d %s, want 200", reply.Status, reply.Body)
			}
		})
	}
}

func TestTheCacheKeepsTheHeaderTheHandlerAnswers(t *testing.T) {
	app := served{handlers: cachedHandlers{channelVary: new("Origin")}, hooks: &scriptedHooks{}, store: &claimStore{}}
	sent := accessRequest{operation: "getChannel", path: "/api/v1/channels/" + userID, headers: bearer()}

	reply, unexpected := app.reply(t, sent, calls.ServeGetChannel)

	assertReports(t, unexpected, 0)

	if got, want := reply.Header.Values("Vary"), []string{"Origin", credentialsVary}; !slices.Equal(got, want) {
		t.Errorf("the lines of Vary are %q, want %q", got, want)
	}
}

func TestAReplyTheClientHoldsKeepsTheHeadersOfItsCache(t *testing.T) {
	app := served{handlers: cachedHandlers{}, hooks: &scriptedHooks{}, store: &claimStore{}}
	sent := accessRequest{operation: "getPreferences", path: preferencesPath, headers: bearer()}

	first, _ := app.reply(t, sent, calls.ServeGetPreferences)
	sent.headers["If-None-Match"] = first.Header.Get("ETag")

	reply, unexpected := app.reply(t, sent, calls.ServeGetPreferences)

	assertReports(t, unexpected, 0)
	assertCacheHeaders(t, reply, callerCache, credentialsVary)

	if reply.Status != http.StatusNotModified || len(reply.Body) != 0 {
		t.Errorf("the answer is %d %s, want 304 without a body", reply.Status, reply.Body)
	}
}

func TestAnErrorHasNoHeaderOfTheCache(t *testing.T) {
	app := served{
		handlers: cachedHandlers{preferencesError: calls.APINotFoundError{}},
		hooks:    &scriptedHooks{}, store: &claimStore{},
	}
	sent := accessRequest{operation: "getPreferences", path: preferencesPath, headers: bearer()}

	reply, unexpected := app.reply(t, sent, calls.ServeGetPreferences)

	assertReplyCode(t, reply, http.StatusNotFound, "api.not_found")
	assertReports(t, unexpected, 0)
	assertCacheHeaders(t, reply, "", "")
}

// The cache of createTask has a directive for its caller too: no-store wins over it.
func TestAReplyNeverStoredByACacheIsStillReplayed(t *testing.T) {
	handlers := &scriptedHandlers{createTask: createsTheTask}
	app := served{handlers: handlers, hooks: &scriptedHooks{}, store: &claimStore{}}
	sent := writeRequest("createTask", tasksPath, shipTask)

	first, _ := app.reply(t, sent, calls.ServeCreateTask)
	replay, unexpected := app.reply(t, sent, calls.ServeCreateTask)

	assertReports(t, unexpected, 0)
	assertHandled(t, handlers, 1)
	assertCacheHeaders(t, first, "no-store", "")
	assertCacheHeaders(t, replay, "no-store", "")
}
