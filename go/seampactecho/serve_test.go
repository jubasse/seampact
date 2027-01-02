package seampactecho_test

import (
	"bytes"
	"compress/gzip"
	"errors"
	"io"
	"net/http"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/jubasse/seampact/go/seampactecho"
	"github.com/labstack/echo/v5"
	"github.com/labstack/echo/v5/middleware"
)

func timeoutHandler(limit time.Duration) echo.MiddlewareFunc {
	return echo.WrapMiddleware(func(next http.Handler) http.Handler { return http.TimeoutHandler(next, limit, "late") })
}

// stacks are the middleware an app commonly puts around every route.
func stacks() map[string][]echo.MiddlewareFunc {
	longMinimum := middleware.GzipWithConfig(middleware.GzipConfig{MinLength: 1024})

	return map[string][]echo.MiddlewareFunc{
		"none":                  nil,
		"recover":               {middleware.Recover()},
		"gzip":                  {middleware.Gzip()},
		"gzip, long minimum":    {longMinimum},
		"context timeout":       {middleware.ContextTimeout(time.Minute)},
		"http.TimeoutHandler":   {timeoutHandler(time.Minute)},
		"gzip over the timeout": {longMinimum, timeoutHandler(time.Minute)},
	}
}

func TestBoundary_ServesAGETOnHEADTooWithOneHandlerCall(t *testing.T) {
	for _, automatic := range []bool{false, true} {
		for _, body := range []string{"a", strings.Repeat("a", 5000)} { // under and over net/http's own buffer
			var calls atomic.Int32

			steps := func(c *echo.Context, x *seampact.Exchange) (seampact.StoredResponse, error) {
				calls.Add(1)

				return answering(body)(c, x)
			}
			seen := &reports{}
			boundary := unchecked(seen.settings(), seampactecho.Route{Operation: get("getTask", "/v1/tasks"), Steps: steps})
			engine := echo.NewWithConfig(echo.Config{Router: echo.NewRouter(echo.RouterConfig{AutoHandleHEAD: automatic})})
			server := serve(t, boundary, engine)

			got := mustSend(t, server, http.MethodGet, "/v1/tasks", nil)
			head := mustSend(t, server, http.MethodHead, "/v1/tasks", nil)

			if got.status != 200 || got.body != body || head.status != 200 || head.body != "" || calls.Load() != 2 {
				t.Fatalf("automatic %v: GET %d, HEAD %d %q, %d calls", automatic, got.status, head.status, head.body, calls.Load())
			}

			for _, name := range []string{"Content-Type", "Content-Length"} {
				if head.header.Get(name) == "" || head.header.Get(name) != got.header.Get(name) {
					t.Errorf("automatic %v: %s is %q on GET, %q on HEAD", automatic, name, got.header.Get(name), head.header.Get(name))
				}
			}

			if seen.all() != "" {
				t.Errorf("reported %q", seen.all())
			}
		}
	}
}

func TestBoundary_ServesAPercentEncodedTextAndATextWithAColon(t *testing.T) {
	// The request path as a client writes it, for the template the contract gives the core.
	cases := map[string]struct{ template, path string }{
		"space":                      {"/v1/a%20b/{id}", "/v1/a%20b/1"},
		"space, encoded parameter":   {"/v1/a%20b/{id}", "/v1/a%20b/x%2Fy"},
		"accent":                     {"/v1/caf%C3%A9", "/v1/caf%C3%A9"},
		"accent, encoded parameter":  {"/v1/caf%C3%A9/{id}", "/v1/caf%C3%A9/x%3Ay"},
		"encoded slash in a text":    {"/v1/a%2Fb", "/v1/a%2Fb"},
		"colon":                      {"/v1/a:b/{id}", "/v1/a:b/1"},
		"verb after a parameter":     {"/v1/tasks/{id}:cancel", "/v1/tasks/1:cancel"},
		"text Go would have encoded": {"/v1/a!/{id}", "/v1/a!/1"},
		"both encodings":             {"/v1/a!%20b", "/v1/a!%20b"},
		"closing brace":              {"/v1/x%7Dy", "/v1/x%7Dy"},
		"opening brace":              {"/v1/x%7By/{id}", "/v1/x%7By/1"},
		"braces, encoded parameter":  {"/v1/%7Bid%7D/{id}", "/v1/%7Bid%7D/a%2Fb"},
		"brace and a colon":          {"/v1/a:%7D/{id}:cancel", "/v1/a:%7D/1:cancel"},
	}

	for name, test := range cases {
		route := seampactecho.Route{Operation: get("read", test.template), Steps: answering(name)}
		server := serve(t, unchecked(seampactecho.Settings{}, route), echo.New())

		if got := mustSend(t, server, http.MethodGet, test.path, nil); got.status != 200 || got.body != name {
			t.Errorf("%s: %s answered %d %q", name, test.path, got.status, got.body)
		}
	}
}

func TestBoundary_AnswersAnEmptyOrSlashedParameterWithTheNotFoundAndDecodesTheOthers(t *testing.T) {
	steps := func(_ *echo.Context, x *seampact.Exchange) (seampact.StoredResponse, error) {
		var issues seampact.Issues

		id, found := x.Path(&issues).Required("id")
		if !found {
			return seampact.StoredResponse{}, x.Invalid(&issues)
		}

		return seampact.StoredResponse{Status: http.StatusOK, Body: []byte(id.Text())}, nil
	}
	seen := &reports{}
	boundary := unchecked(seen.settings(),
		seampactecho.Route{Operation: get("read", "/v1/tasks/{id}"), Steps: steps},
		// A template of its own: beside a longer route, echo's last parameter no longer takes a slash.
		seampactecho.Route{Operation: get("tags", "/v1/notes/{id}/tags"), Steps: steps},
	)
	server := serve(t, boundary, echo.New())

	// An empty last parameter has no route in echo: the 404 route of the api answers it, not its operation.
	for _, path := range []string{"/v1/notes//tags", "/v1/tasks/a/b"} {
		got := mustSend(t, server, http.MethodGet, path, nil)
		if got.status != 404 || got.body != `{"code":"api.not_found"}` {
			t.Errorf("%s: %d %q", path, got.status, got.body)
		}
	}

	for path, id := range map[string]string{"/v1/tasks/a%2Fb": "a/b", "/v1/tasks/x%20y": "x y"} {
		if got := mustSend(t, server, http.MethodGet, path, nil); got.status != 200 || got.body != id {
			t.Errorf("%s: %d %q", path, got.status, got.body)
		}
	}

	if seen.all() != "" {
		t.Errorf("reported %q", seen.all())
	}
}

type watchedBody struct {
	io.ReadCloser
	isRead *atomic.Bool
}

func (w watchedBody) Read(buffer []byte) (int, error) {
	w.isRead.Store(true)

	return w.ReadCloser.Read(buffer)
}

func taskCreation() *seampact.Operation {
	creation := operation(http.MethodPost, "createTask", "/v1/tasks")
	creation.Request.Body = &seampact.BodyContract{Media: "application/json", LimitBytes: 1000}
	creation.Refusals = []seampact.RefusalContract{{
		Role:  seampact.RefusalPayloadTooLarge,
		Error: &seampact.ErrorContract{Code: "api.payload_too_large", Status: 413, Nature: "refused"},
	}}

	return creation
}

func TestBoundary_RefusesARequestBeforeCheckWithoutReadingItsBody(t *testing.T) {
	var isRead, isCalled atomic.Bool

	steps := func(c *echo.Context, x *seampact.Exchange) (seampact.StoredResponse, error) {
		isCalled.Store(true)

		return answering("created")(c, x)
	}
	seen := &reports{}
	boundary := unchecked(seen.settings(), seampactecho.Route{Operation: taskCreation(), Steps: steps})
	engine := echo.New()
	engine.Use(func(next echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			c.Request().Body = watchedBody{ReadCloser: c.Request().Body, isRead: &isRead}

			return next(c)
		}
	})

	if err := boundary.Register(engine); err != nil {
		t.Fatal(err)
	}

	server := listen(t, engine)
	got := mustSend(t, server, http.MethodPost, "/v1/tasks", strings.NewReader(`{}`), "Content-Type: application/json")

	if got.status != 500 || got.body != `{"code":"api.internal"}` || isRead.Load() || isCalled.Load() {
		t.Errorf("%d %q, read %v, called %v", got.status, got.body, isRead.Load(), isCalled.Load())
	}

	if !strings.Contains(seen.all(), "call Check") {
		t.Errorf("reported %q", seen.all())
	}
}

func TestBoundary_KeepsTheReplyAHookWroteAndReportsItOnce(t *testing.T) {
	hooks := map[string]struct {
		write  func(c *echo.Context) error
		status int
		body   string
	}{
		"text":   {func(c *echo.Context) error { return c.String(418, "hook") }, 418, "hook"},
		"status": {func(c *echo.Context) error { return c.NoContent(418) }, 418, ""},
		"flush":  {func(c *echo.Context) error { return http.NewResponseController(c.Response()).Flush() }, 200, ""},
	}

	for stack, chain := range stacks() {
		for name, hook := range hooks {
			if name == "flush" && strings.Contains(stack, "imeout") && stack != "context timeout" {
				continue // http.TimeoutHandler does not support flushing
			}

			t.Run(stack+"/"+name, func(t *testing.T) {
				steps := func(c *echo.Context, x *seampact.Exchange) (seampact.StoredResponse, error) {
					if err := hook.write(c); err != nil {
						return seampact.StoredResponse{}, err
					}

					return answering("contract")(c, x)
				}
				seen := &reports{}
				boundary := unchecked(seen.settings(), seampactecho.Route{Operation: get("read", "/v1/tasks"), Steps: steps})
				server := serve(t, boundary, echo.New(), chain...)

				got := mustSend(t, server, http.MethodGet, "/v1/tasks", nil, acceptGzip)
				if got.status != hook.status || plain(t, got) != hook.body {
					t.Errorf("%d %q", got.status, plain(t, got))
				}

				if strings.Count(seen.all(), "already wrote") != 1 {
					t.Errorf("reported %q", seen.all())
				}
			})
		}
	}
}

func TestBoundary_ReportsAMiddlewareThatWroteAndCallsNext(t *testing.T) {
	writer := func(next echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			if err := c.String(418, "early "); err != nil {
				return err
			}

			return next(c)
		}
	}

	for stack, chain := range stacks() {
		t.Run(stack, func(t *testing.T) {
			seen := &reports{}
			route := seampactecho.Route{Operation: get("read", "/v1/tasks"), Steps: answering("contract")}
			server := serve(t, unchecked(seen.settings(), route), echo.New(), append(chain, writer)...)

			got, err := send(t, server, http.MethodGet, "/v1/tasks", nil, acceptGzip)
			isReported := strings.Contains(seen.all(), "already wrote")

			// The bytes wait in Gzip's buffer, out of reach of Committed and of the recorder: both replies leave in one
			// write, longer than the Content-Length of the second, and net/http sends none of it.
			if stack == "gzip, long minimum" {
				if isReported || err == nil || got.body != "" {
					t.Errorf("another answer than recorded: %d %q %v, reported %v", got.status, got.body, err, isReported)
				}

				return
			}

			if err != nil || !isReported || got.status != 418 || plain(t, got) != "early " {
				t.Errorf("%d %q %v, reported %v", got.status, got.body, err, isReported)
			}
		})
	}
}

func TestBoundary_WritesItsReplyBehindEachStack(t *testing.T) {
	for stack, chain := range stacks() {
		for _, body := range []string{"a", strings.Repeat("a", 5000)} {
			seen := &reports{}
			route := seampactecho.Route{Operation: get("read", "/v1/tasks"), Steps: answering(body)}
			server := serve(t, unchecked(seen.settings(), route), echo.New(), chain...)

			bare := mustSend(t, server, http.MethodGet, "/v1/tasks", nil)
			coded := mustSend(t, server, http.MethodGet, "/v1/tasks", nil, acceptGzip)

			if bare.body != body || bare.header.Get("Content-Length") != strconv.Itoa(len(body)) || plain(t, coded) != body {
				t.Errorf("%s: length %q for %d bytes", stack, bare.header.Get("Content-Length"), len(bare.body))
			}

			if length := coded.header.Get("Content-Length"); length != "" && length != strconv.Itoa(len(coded.body)) {
				t.Errorf("%s: length %q for %d bytes sent", stack, length, len(coded.body))
			}

			if head := mustSend(t, server, http.MethodHead, "/v1/tasks", nil, acceptGzip); head.status != 200 || head.body != "" {
				t.Errorf("%s: HEAD %d %q", stack, head.status, head.body)
			}

			if seen.all() != "" {
				t.Errorf("%s: reported %q", stack, seen.all())
			}
		}
	}
}

// A shared cache would otherwise give the reply of one origin, or a gzip body, to a client it does not suit.
func TestBoundary_KeepsTheVaryOfCORSAndGzipBesideThatOfItsReply(t *testing.T) {
	steps := func(*echo.Context, *seampact.Exchange) (seampact.StoredResponse, error) {
		header := http.Header{"Vary": {"Accept-Language, Authorization, origin"}}

		return seampact.StoredResponse{Status: http.StatusOK, Header: header, Body: []byte(strings.Repeat("a", 2048))}, nil
	}
	boundary := unchecked(seampactecho.Settings{}, seampactecho.Route{Operation: get("read", "/v1/tasks"), Steps: steps})
	server := serve(t, boundary, echo.New(), middleware.CORS("https://a.test", "https://b.test"), middleware.Gzip())

	got := mustSend(t, server, http.MethodGet, "/v1/tasks", nil, "Origin: https://a.test", acceptGzip)

	const want = "Origin, Accept-Encoding, Accept-Language, Authorization"
	if vary := got.header.Values("Vary"); len(vary) != 1 || vary[0] != want {
		t.Errorf("Vary %q, want %q", vary, want)
	}
}

func TestBoundary_AnswersAPanicWithThe500AndCutsTheConnectionOnAbort(t *testing.T) {
	for stack, chain := range stacks() {
		t.Run(stack, func(t *testing.T) {
			var raised atomic.Value

			raised.Store(any(http.ErrAbortHandler))

			steps := func(*echo.Context, *seampact.Exchange) (seampact.StoredResponse, error) { panic(raised.Load()) }
			seen := &reports{}
			boundary := unchecked(seen.settings(), seampactecho.Route{Operation: taskCreation(), Steps: steps})
			server := serve(t, boundary, echo.New(), chain...)
			create := func() (answer, error) {
				return send(t, server, http.MethodPost, "/v1/tasks", strings.NewReader(`{}`),
					"Content-Type: application/json", acceptGzip)
			}

			if got, err := create(); err == nil {
				t.Errorf("abort answered %d %q", got.status, got.body)
			}

			if seen.all() != "" {
				t.Errorf("abort reported %q", seen.all())
			}

			raised.Store(any(errors.New("boom")))

			got, err := create()
			if err != nil || got.status != 500 || plain(t, got) != `{"code":"api.internal"}` {
				t.Errorf("panic: %d %q %v", got.status, got.body, err)
			}

			if seen.all() != "panic: boom" {
				t.Errorf("reported %q", seen.all())
			}
		})
	}
}

func maxBytes(limit int64) echo.MiddlewareFunc {
	return func(next echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			c.Request().Body = http.MaxBytesReader(c.Response(), c.Request().Body, limit)

			return next(c)
		}
	}
}

// chunked hides the length of a body, so that the client announces none.
func chunked(body []byte) io.Reader { return struct{ io.Reader }{bytes.NewReader(body)} }

func gzipped(t *testing.T, body string) []byte {
	t.Helper()

	var coded bytes.Buffer

	writer := gzip.NewWriter(&coded)
	if _, err := writer.Write([]byte(body)); err != nil {
		t.Fatal(err)
	}

	if err := writer.Close(); err != nil {
		t.Fatal(err)
	}

	return coded.Bytes()
}

func TestBoundary_AnswersTheBodyLimitOfTheAppWithThe413OfTheContract(t *testing.T) {
	// The second text does not compress under the limit.
	long := `{"title":"` + strings.Repeat("a", 100) + `"}`
	random := `{"title":"q8Zp1LxV0nTe7YwKc3RbUu5HsJd9MfGa2oIi6XrNvEtBkQlWzCyPh4SgDjFmAO"}`
	contract := `{"code":"api.payload_too_large"}`

	for name, limit := range map[string]echo.MiddlewareFunc{
		"BodyLimit": middleware.BodyLimit(50), "MaxBytesReader": maxBytes(50),
	} {
		seen := &reports{}
		route := seampactecho.Route{Operation: taskCreation(), Steps: answering("created")}
		server := serve(t, unchecked(seen.settings(), route), echo.New(), limit)
		create := func(body io.Reader, headers ...string) answer {
			headers = append(headers, "Content-Type: application/json")

			return mustSend(t, server, http.MethodPost, "/v1/tasks", body, headers...)
		}

		if got := create(chunked([]byte(long))); got.status != 413 || got.body != contract {
			t.Errorf("%s, chunked: %d %q", name, got.status, got.body)
		}

		got := create(chunked(gzipped(t, random)), "Content-Encoding: gzip")
		if got.status != 413 || got.body != contract {
			t.Errorf("%s, gzip: %d %q", name, got.status, got.body)
		}

		if got := create(strings.NewReader(`{"title":"a"}`)); got.status != 200 {
			t.Errorf("%s, under the limit: %d %q", name, got.status, got.body)
		}

		if seen.all() != "" {
			t.Errorf("%s: reported %q", name, seen.all())
		}
	}
}

func mark(name string) echo.MiddlewareFunc {
	return func(next echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			c.Response().Header().Add("X-Order", name)

			return next(c)
		}
	}
}

func TestBoundary_AsksTheMiddlewareOfAnOperationOnceAndRunsItOnHEADToo(t *testing.T) {
	var asked []string

	settings := seampactecho.Settings{Middleware: func(operation string) []echo.MiddlewareFunc {
		asked = append(asked, operation)

		if operation != "read" {
			return nil
		}

		return []echo.MiddlewareFunc{mark("first"), mark("second")}
	}}
	boundary := unchecked(settings,
		seampactecho.Route{Operation: get("read", "/v1/a%20b"), Steps: answering("read")},
		seampactecho.Route{Operation: taskCreation(), Steps: answering("created")},
	)
	server := serve(t, boundary, echo.New(), mark("app"))

	for _, method := range []string{http.MethodGet, http.MethodHead} {
		got := mustSend(t, server, method, "/v1/a%20b", nil)
		if order := strings.Join(got.header.Values("X-Order"), " "); got.status != 200 || order != "app first second" {
			t.Errorf("%s: %d, %s", method, got.status, order)
		}
	}

	got := mustSend(t, server, http.MethodPost, "/v1/tasks", strings.NewReader(`{}`), "Content-Type: application/json")
	if order := strings.Join(got.header.Values("X-Order"), " "); got.status != 200 || order != "app" {
		t.Errorf("POST: %d, %s", got.status, order)
	}

	if strings.Join(asked, " ") != "read createTask" {
		t.Errorf("asked for %v", asked)
	}
}

func TestBoundary_GivesTheEchoContextToTheFunctionForUnexpectedErrors(t *testing.T) {
	var path atomic.Value

	var failed atomic.Value

	settings := seampactecho.Settings{OnUnexpectedError: func(c *echo.Context, _ error, failure seampact.Failure) {
		path.Store(c.Request().URL.Path)
		failed.Store(failure.API + "." + failure.Operation)
	}}
	steps := func(*echo.Context, *seampact.Exchange) (seampact.StoredResponse, error) { panic("boom") }
	boundary := unchecked(settings, seampactecho.Route{Operation: get("read", "/v1/tasks"), Steps: steps})
	server := serve(t, boundary, echo.New())

	mustSend(t, server, http.MethodGet, "/v1/tasks", nil)

	if path.Load() != "/v1/tasks" || failed.Load() != "api.read" {
		t.Errorf("%v %v", path.Load(), failed.Load())
	}
}
