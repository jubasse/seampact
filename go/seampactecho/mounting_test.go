package seampactecho_test

import (
	"net/http"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/seampactecho"
	"github.com/labstack/echo/v5"
)

func page(c *echo.Context) error { return c.String(http.StatusOK, "app page") }

func notFoundOf(id string) string { return `{"code":"` + id + `.not_found"}` }

func assertAnswer(t *testing.T, got answer, request string, status int, body string) {
	t.Helper()

	if got.status != status || strings.TrimSpace(got.body) != body {
		t.Errorf("%s: %d %q, want %d %q", request, got.status, got.body, status, body)
	}
}

func TestBoundary_Register_KeepsACatchAllOfTheAppFromTheBasePath(t *testing.T) {
	const echoNotFound = `{"message":"Not Found"}`

	for name, test := range map[string]struct {
		add       func(e *echo.Echo)
		elsewhere string
	}{
		"none":          {func(*echo.Echo) {}, echoNotFound},
		"GET /*":        {func(e *echo.Echo) { e.GET("/*", page) }, "app page"},
		"Any /*":        {func(e *echo.Echo) { e.Any("/*", page) }, "app page"},
		"GET /:page":    {func(e *echo.Echo) { e.GET("/:page", page) }, "app page"},
		"GET /:a/:b":    {func(e *echo.Echo) { e.GET("/:a/:b", page) }, echoNotFound},
		"GET /v:number": {func(e *echo.Echo) { e.GET("/v:number", page) }, echoNotFound},
		"RouteNotFound": {func(e *echo.Echo) { e.RouteNotFound("/*", page) }, "app page"},
		"a group":       {func(e *echo.Echo) { e.Group("", mark("group")).GET("/*", page) }, "app page"},
	} {
		for _, isBefore := range []bool{true, false} {
			t.Run(name, func(t *testing.T) {
				engine := echo.New()
				boundary := boundaryOf("api", "/v1",
					get("read", "/v1/tasks/{id}"), operation(http.MethodPost, "create", "/v1/tasks"), get("tags", "/v1/tasks/{id}/tags"),
					get("note", "/v1/notes/{id}"))

				if isBefore {
					test.add(engine)
				}

				mustRegister(t, engine, boundary)

				if !isBefore {
					test.add(engine)
				}

				wrap(engine, boundary)
				mustCheck(t, engine, boundary)

				server := listen(t, engine)

				for _, request := range []string{
					"GET /v1", "GET /v1/", "GET /v1/unknown", "GET /v1/a/b/c", "GET /v1/tasks", "OPTIONS /v1/unknown",
					"DELETE /v1/tasks/7", "GET /v1/tasks/", "GET /v1/tasks/7/", "GET /v1/notes/",
				} {
					method, path, _ := strings.Cut(request, " ")
					assertAnswer(t, mustSend(t, server, method, path, nil), request, 404, notFoundOf("api"))
				}

				assertAnswer(t, mustSend(t, server, http.MethodGet, "/v1/tasks/7", nil), "the contract's", 200, "read")
				assertAnswer(t, mustSend(t, server, http.MethodGet, "/about", nil), "elsewhere", statusFor(test.elsewhere), test.elsewhere)
			})
		}
	}
}

func statusFor(body string) int {
	if body == "app page" {
		return http.StatusOK
	}

	return http.StatusNotFound
}

func TestBoundary_Register_AnswersTheNotFoundOfAnApiAtTheRoot(t *testing.T) {
	for _, base := range []string{"", "/"} {
		engine := echo.New()
		boundary := boundaryOf("root", base, get("things", "/things"))
		mustRegister(t, engine, boundary)
		wrap(engine, boundary)
		mustCheck(t, engine, boundary)

		server := listen(t, engine)

		for _, path := range []string{"/", "/unknown", "/things/7"} {
			assertAnswer(t, mustSend(t, server, http.MethodGet, path, nil), path, 404, notFoundOf("root"))
		}

		engine.GET("/*", page)

		if err := boundary.Check(engine); err == nil || !strings.Contains(err.Error(), "'GET /{*rest}'") {
			t.Errorf("a catch-all beside an api at the root: %v", err)
		}
	}
}

func TestBoundary_Register_AnswersTheNotFoundUnderAPercentEncodedBasePath(t *testing.T) {
	engine := echo.New()
	boundary := boundaryOf("api", "/a%20b", get("things", "/a%20b/things"))
	mustRegister(t, engine, boundary)
	engine.GET("/*", page)
	wrap(engine, boundary)
	mustCheck(t, engine, boundary)

	server := listen(t, engine)
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/a%20b/things", nil), "served", 200, "things")

	// The second is matched as received, since Go would not write its %2F.
	for _, path := range []string{"/a%20b/unknown", "/a%20b/x%2Fy", "/a%20b"} {
		assertAnswer(t, mustSend(t, server, http.MethodGet, path, nil), path, 404, notFoundOf("api"))
	}
}

func TestBoundary_Register_AnswersTheNotFoundUnderABasePathWithBraces(t *testing.T) {
	engine := echo.New()
	boundary := boundaryOf("api", "/a%7Bb%7D", get("things", "/a%7Bb%7D/things"))
	mustRegister(t, engine, boundary)
	engine.GET("/*", page)
	mustCheck(t, engine, boundary)
	wrap(engine, boundary)

	server := listen(t, engine)
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/a%7Bb%7D/things", nil), "served", 200, "things")

	for _, path := range []string{"/a%7Bb%7D/unknown", "/a%7Bb%7D"} {
		assertAnswer(t, mustSend(t, server, http.MethodGet, path, nil), path, 404, notFoundOf("api"))
	}
}

// The 404 routes hide echo's own 405 and OPTIONS answers: the reference is an engine without them.
func TestBoundary_Register_KeepsTheAnswerOfEchoToAnUnservedMethod(t *testing.T) {
	bare := echo.New()
	bare.GET("/v1/things/:id", page)
	bare.HEAD("/v1/things/:id", page)
	bare.PUT("/v1/things/:id", page)

	reference := listen(t, bare)

	for name, hasCatchAll := range map[string]bool{"alone": false, "beside a catch-all": true} {
		t.Run(name, func(t *testing.T) {
			engine := echo.New()
			// Two apis share the base path: the 404 routes of one replace the other's.
			first := boundaryOf("first", "/v1", get("read", "/v1/things/{id}"))
			second := boundaryOf("second", "/v1", operation(http.MethodPut, "replace", "/v1/things/{id}"))
			mustRegister(t, engine, first, second)

			if hasCatchAll {
				engine.Any("/*", page)
			}

			mustCheck(t, engine, first, second)

			server := listen(t, engine)

			for _, request := range []string{
				"DELETE /v1/things/7", "OPTIONS /v1/things/7", "GET /v1/unknown", "OPTIONS /v1/unknown", "GET /v1",
			} {
				method, path, _ := strings.Cut(request, " ")
				got, want := mustSend(t, server, method, path, nil), mustSend(t, reference, method, path, nil)

				assertAnswer(t, got, request, want.status, strings.TrimSpace(want.body))

				if got.header.Get("Allow") != want.header.Get("Allow") {
					t.Errorf("%s: Allow %q, want %q", request, got.header.Get("Allow"), want.header.Get("Allow"))
				}
			}
		})
	}
}

// An app whose router matches the decoded path sends a served method to the 404 route.
func TestBoundary_Register_AnswersAServedMethodOnItsNotFoundRouteWithThe404(t *testing.T) {
	engine := echo.NewWithConfig(echo.Config{Router: echo.NewRouter(echo.RouterConfig{UseEscapedPathForMatching: true})})
	boundary := boundaryOf("api", "/v1", get("items", "/v1/things/{id}/items"))
	mustRegister(t, engine, boundary)
	wrap(engine, boundary)
	mustCheck(t, engine, boundary)

	got := mustSend(t, listen(t, engine), http.MethodGet, "/v1/things/a%2Fb/items", nil)
	assertAnswer(t, got, "a%2Fb", 404, notFoundOf("api"))

	if got.header.Get("Allow") != "" {
		t.Errorf("Allow %q", got.header.Get("Allow"))
	}
}

func TestBoundary_Register_RefusesASecondCall(t *testing.T) {
	boundary := boundaryOf("api", "/v1", get("read", "/v1/tasks/{id}"))
	mustRegister(t, echo.New(), boundary)

	err := boundary.Register(echo.New())
	if err == nil || !strings.Contains(err.Error(), `api "api" is already registered`) {
		t.Errorf("%v", err)
	}
}

func TestBoundary_Register_ListsEveryRouteEchoRefuses(t *testing.T) {
	engine := echo.NewWithConfig(echo.Config{Router: echo.NewRouter(echo.RouterConfig{})})
	engine.GET("/v1/one", page)
	engine.GET("/v1/two", page)

	err := boundaryOf("api", "/v1", get("one", "/v1/one"), get("two", "/v1/two")).Register(engine)
	if err == nil || !strings.Contains(err.Error(), "GET /v1/one") || !strings.Contains(err.Error(), "GET /v1/two") {
		t.Errorf("%v", err)
	}
}

func TestBoundary_RegisterGroup(t *testing.T) {
	for name, test := range map[string]struct{ base, group, stated, refusal string }{
		"the start of mount":      {"/api/v1", "/api", "/api", ""},
		"the whole base path":     {"/api/v1", "/api/v1", "/api/v1", ""},
		"no prefix":               {"/api/v1", "", "", ""},
		"a colon":                 {"/a:b/v1", `/a\:b`, `/a\:b`, ""},
		"a trailing slash":        {"/api/v1", "/api/", "/api/", ""},
		"before an encoded text":  {"/api/a%20b", "/api", "/api", ""},
		"half a segment":          {"/api/v1", "/ap", "/ap", "'mount'"},
		"another prefix":          {"/api/v1", "/other", "/other", "'mount'"},
		"a parameter":             {"/api/v1", "/:tenant", "/:tenant", "'mount'"},
		"an encoded text":         {"/a%20b/v1", "/a b", "/a b", "call Register on the engine"},
		"another one than stated": {"/api/v1", "/other", "/api", "/api/v1/things/:id is served at /other/v1/things/:id"},
		"not stated":              {"/api/v1", "/api", "", "/api/v1/things/:id is served at /api/api/v1/things/:id"},
	} {
		t.Run(name, func(t *testing.T) {
			engine := echo.New()
			engine.GET("/*", page)

			boundary := boundaryOf("api", test.base, get("things", test.base+"/things/{id}"))

			err := boundary.RegisterGroup(test.stated, engine.Group(test.group, mark("group")))
			if test.refusal != "" {
				if err == nil || strings.Count(err.Error(), test.refusal) != 1 {
					t.Errorf("%v", err)
				}

				return
			}

			if err != nil {
				t.Fatal(err)
			}

			wrap(engine, boundary)
			mustCheck(t, engine, boundary)

			server := listen(t, engine)

			got := mustSend(t, server, http.MethodGet, test.base+"/things/7", nil)
			assertAnswer(t, got, "served", 200, "things")

			for _, request := range []string{"GET " + test.base + "/unknown", "POST " + test.base + "/things/7", "GET " + test.base} {
				method, path, _ := strings.Cut(request, " ")
				got = mustSend(t, server, method, path, nil)
				assertAnswer(t, got, request, 404, notFoundOf("api"))

				if got.header.Get("X-Order") != "group" {
					t.Errorf("%s: the middleware of the group did not run", request)
				}
			}
		})
	}
}

func TestBoundary_Check_RefusesAUseThatComesAfterRegisterGroup(t *testing.T) {
	engine := echo.New()
	group := engine.Group("/v1")
	boundary := boundaryOf("api", "/v1", get("read", "/v1/tasks/{id}"))

	if err := boundary.RegisterGroup("/v1", group); err != nil {
		t.Fatal(err)
	}

	group.Use(mark("late"))

	err := boundary.Check(engine)
	if err == nil || !strings.Contains(err.Error(), "call Group.Use before RegisterGroup") {
		t.Errorf("%v", err)
	}
}

var _ seampactecho.Router = (*echo.Group)(nil)
