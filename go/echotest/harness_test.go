package echotest_test

import (
	"bytes"
	"compress/gzip"
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/echotest/generated/calls"
	"github.com/jubasse/seampact/go/echotest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
	"github.com/jubasse/seampact/go/seampactecho"
	"github.com/labstack/echo/v5"
)

const (
	userID          = "3f8a1c52-9d4e-4b7a-8c21-0e5f6a7b8c9d"
	channelID       = "7b2d9e14-6a3c-4f58-9b07-1c2d3e4f5a6b"
	createTaskPath  = "/api/v1/channels/" + channelID + "/tasks"
	createTaskBody  = `{"title":"water the plants"}`
	serverTimeLimit = 5 * time.Second
)

// app answers what createTask calls. A call of another operation or hook panics.
type app struct {
	calls.Handlers
	calls.Hooks

	authenticate func(c *echo.Context) (*schemas.UserPrincipal, error)
	create       func(ctx context.Context, in calls.CreateTaskInput)

	createCalls atomic.Int32
}

func (a *app) AuthenticateUser(c *echo.Context, _ calls.AuthenticateUserRequest) (*schemas.UserPrincipal, error) {
	if a.authenticate != nil {
		return a.authenticate(c)
	}

	return &schemas.UserPrincipal{UserID: userID}, nil
}

func (a *app) ResolveChannel(_ *echo.Context, req calls.ResolveChannelRequest) (*seampact.ResolvedScope, error) {
	return &seampact.ResolvedScope{ID: req.ID}, nil
}

func (a *app) DecideRuleThrottle(*echo.Context, calls.DecideRuleThrottleRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (a *app) DecideRightRoles(*echo.Context, calls.DecideRightRolesRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (a *app) DecideRightTasksSeeState(*echo.Context, calls.DecideRightTasksSeeStateRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (a *app) DecideRightTasksSeeEffort(*echo.Context, calls.DecideRightTasksSeeEffortRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (a *app) CreateTask(ctx context.Context, in calls.CreateTaskInput) (calls.CreateTaskResult, error) {
	number := a.createCalls.Add(1)

	if a.create != nil {
		a.create(ctx, in)
	}

	// Each call makes another task, so that a second call cannot pass for a replay.
	task := schemas.Task{
		TaskID:    channelID,
		Title:     in.Body.Title,
		State:     schemas.TaskStateOpen,
		Version:   int64(number),
		CreatedAt: time.Unix(0, 0).UTC(),
	}

	return calls.CreateTaskResponse201{Body: task, Location: createTaskPath + "/" + task.TaskID}, nil
}

// memoryStore keeps the claims of one server, without their lifetime.
type memoryStore struct {
	mutex  sync.Mutex
	claims map[string]*storedClaim
}

type storedClaim struct {
	owner       string
	fingerprint string
	reply       *seampact.StoredResponse
}

func (s *memoryStore) Begin(_ context.Context, claim seampact.IdempotencyClaim) (seampact.IdempotencyBegin, error) {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	known, isKnown := s.claims[claim.ID.Key]

	switch {
	case !isKnown:
		s.claims[claim.ID.Key] = &storedClaim{owner: claim.ID.Owner, fingerprint: claim.Fingerprint}
		return seampact.IdempotencyBegin{State: seampact.IdempotencyStarted}, nil
	case known.fingerprint != claim.Fingerprint:
		return seampact.IdempotencyBegin{State: seampact.IdempotencyMismatch}, nil
	case known.reply == nil:
		return seampact.IdempotencyBegin{State: seampact.IdempotencyRunning}, nil
	default:
		return seampact.IdempotencyBegin{State: seampact.IdempotencyReplay, Reply: *known.reply}, nil
	}
}

func (s *memoryStore) Complete(_ context.Context, claim seampact.ClaimID, reply seampact.StoredResponse) error {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	if known, isKnown := s.claims[claim.Key]; isKnown && known.owner == claim.Owner {
		known.reply = &reply
	}

	return nil
}

func (s *memoryStore) Abandon(_ context.Context, claim seampact.ClaimID) error {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	if known, isKnown := s.claims[claim.Key]; isKnown && known.owner == claim.Owner {
		delete(s.claims, claim.Key)
	}

	return nil
}

// serve mounts the api of calls on a real server, behind the given middleware. An unexpected error fails the test.
func (a *app) serve(t *testing.T, middleware ...echo.MiddlewareFunc) *httptest.Server {
	t.Helper()

	engine := echo.New()
	engine.Use(middleware...)

	return serveAPIs(t, engine, a.api(t))
}

// api builds the api of calls on this app, with an empty store.
func (a *app) api(t *testing.T) *calls.API {
	t.Helper()

	api, err := calls.New(a, a, calls.Options{
		IdempotencyStore: &memoryStore{claims: map[string]*storedClaim{}},
		OnUnexpectedError: func(_ *echo.Context, err error, _ seampact.Failure) {
			t.Errorf("unexpected error: %v", err)
		},
	})
	if err != nil {
		t.Fatal(err)
	}

	return api
}

// mountable is what the API of every generated package offers to mount it.
type mountable interface {
	Register(router seampactecho.Router) error
	ErrorHandler(next echo.HTTPErrorHandler) echo.HTTPErrorHandler
	Check(engine *echo.Echo) error
}

// serveAPIs mounts the apis on the engine, beside what it already serves, and starts a real server on it.
// Each api is checked once all of them are mounted.
func serveAPIs(t *testing.T, engine *echo.Echo, apis ...mountable) *httptest.Server {
	t.Helper()

	for _, api := range apis {
		if err := api.Register(engine); err != nil {
			t.Fatal(err)
		}

		engine.HTTPErrorHandler = api.ErrorHandler(engine.HTTPErrorHandler)
	}

	for _, api := range apis {
		if err := api.Check(engine); err != nil {
			t.Fatal(err)
		}
	}

	server := httptest.NewServer(engine)
	t.Cleanup(server.Close)

	return server
}

func gzipped(t *testing.T, text string) string {
	t.Helper()

	var compressed bytes.Buffer

	writer := gzip.NewWriter(&compressed)
	if _, err := writer.Write([]byte(text)); err != nil {
		t.Fatal(err)
	}

	if err := writer.Close(); err != nil {
		t.Fatal(err)
	}

	return compressed.String()
}

type answer struct {
	status int
	header http.Header
	body   string
}

// createHeaders are those of a createTask that is served.
func createHeaders() http.Header {
	return http.Header{
		"Authorization":   {"Bearer token"},
		"Content-Type":    {"application/json"},
		"Idempotency-Key": {"key-1"},
	}
}

func post(t *testing.T, server *httptest.Server, path string, headers http.Header, body string) answer {
	t.Helper()

	return send(t, server, http.MethodPost, path, headers, strings.NewReader(body))
}

func get(t *testing.T, server *httptest.Server, path string, headers http.Header) answer {
	t.Helper()

	return send(t, server, http.MethodGet, path, headers, http.NoBody)
}

func send(t *testing.T, server *httptest.Server, method, path string, headers http.Header, body io.Reader) answer {
	t.Helper()

	ctx, cancel := context.WithTimeout(t.Context(), serverTimeLimit)
	defer cancel()

	request, err := http.NewRequestWithContext(ctx, method, server.URL+path, body)
	if err != nil {
		t.Fatal(err)
	}

	request.Header = headers

	response, err := server.Client().Do(request)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = response.Body.Close() }()

	received, err := io.ReadAll(response.Body)
	if err != nil {
		t.Fatal(err)
	}

	return answer{status: response.StatusCode, header: response.Header, body: string(received)}
}
