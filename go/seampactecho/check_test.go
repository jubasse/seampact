package seampactecho_test

import (
	"context"
	"net/http"
	"runtime"
	"strings"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/jubasse/seampact/go/seampactecho"
	"github.com/labstack/echo/v5"
)

func checked(engine *echo.Echo, boundary *seampactecho.Boundary) string {
	if err := boundary.Check(engine); err != nil {
		return err.Error()
	}

	return ""
}

func TestBoundary_Check_ListsEveryProblemInOneError(t *testing.T) {
	registered := echo.New()
	boundary := boundaryOf("api", "/v1",
		get("read", "/v1/tasks/{id}"), get("list", "/v1/tasks"), operation(http.MethodPost, "create", "/v1/tasks"))
	mustRegister(t, registered, boundary)

	registered.GET("/v1/tasks/:other", page)
	registered.POST("/v1/tasks", page)
	registered.RouteNotFound("/v1/*", page)
	registered.GET("/v1/docs/:page/*", page)
	registered.Any(`/v1/a\:b/:id\:verb`, page)
	registered.GET("/about", page)

	got := strings.Split(checked(registered, boundary), "\n")
	want := []string{
		`api "api": the operation "read" was replaced by another route of its path: 'GET /v1/tasks/:other'; remove that route`,
		`api "api": the operation "create" was replaced by another route of its path: 'POST /v1/tasks'; remove that route`,
		`api "api": its 404 was replaced on '/v1/*': call Group.Use before RegisterGroup, and remove a RouteNotFound route of the app there`,
		`api "api": these app routes are outside the contract and not allow-listed: 'GET /v1/docs/{page}/{*rest}', 'ALL /v1/a:b/{id}:verb'; `,
	}

	if len(got) != len(want) {
		t.Fatalf("%d problems:\n%s", len(got), strings.Join(got, "\n"))
	}

	for index, problem := range want {
		if !strings.HasPrefix(got[index], problem) {
			t.Errorf("got  %s\nwant %s", got[index], problem)
		}
	}
}

// echo keeps the decoded and the received route of a text with a brace apart, Check reads them as one place.
func TestBoundary_Check_NamesARouteThatReplacedATextWithABraceOnce(t *testing.T) {
	engine := echo.New()
	boundary := boundaryOf("api", "/v1", get("read", "/v1/x%7Dy"))
	mustRegister(t, engine, boundary)
	engine.GET("/v1/x}y", page)

	got := checked(engine, boundary)
	if strings.Count(got, "'GET /v1/x}y'") != 1 {
		t.Errorf("got %s", got)
	}
}

func TestBoundary_Check_NamesRegisterForAnEngineWithoutTheApi(t *testing.T) {
	for name, operations := range map[string][]*seampact.Operation{
		`does not serve the operations "read", "list": call Register`: {get("read", "/v1/tasks/{id}"), get("list", "/v1/tasks")},
		"does not serve it: call Register":                            nil,
	} {
		boundary := boundaryOf("api", "/v1", operations...)
		mustRegister(t, echo.New(), boundary)

		got := checked(echo.New(), boundary)
		if !strings.Contains(got, name) || strings.Contains(got, "\n") {
			t.Errorf("%q, want %q", got, name)
		}
	}
}

func TestBoundary_Check_ObeysTheFrameworkRoutesOfTheConfig(t *testing.T) {
	for name, test := range map[string]struct {
		check   seampact.FrameworkRouteCheck
		allowed []seampact.FrameworkRoute
		refused string
	}{
		"under the base path": {seampact.FrameworkRoutesUnderBasePaths, nil, "'GET /v1/docs/{page}'"},
		"allowed":             {seampact.FrameworkRoutesUnderBasePaths, []seampact.FrameworkRoute{{Method: "GET", Path: "/v1/docs/*"}}, ""},
		"strict":              {seampact.FrameworkRoutesStrict, nil, "'GET /v1/docs/{page}', 'GET /{*rest}', 'GET /about'"},
		"strict, all allowed": {seampact.FrameworkRoutesStrict, []seampact.FrameworkRoute{{Path: "/**"}}, ""},
		"off":                 {seampact.FrameworkRoutesOff, nil, ""},
	} {
		t.Run(name, func(t *testing.T) {
			routes := routesOf(get("read", "/v1/tasks/{id}"))
			api := apiOf("api", "/v1", routes...)
			api.FrameworkRouteCheck, api.FrameworkRoutes = test.check, test.allowed

			engine := echo.New()
			boundary := seampactecho.New(api, routes, seampactecho.Settings{})
			mustRegister(t, engine, boundary)

			engine.GET("/v1/docs/:page", page)
			engine.GET("/*", page)
			engine.GET("about", page)
			engine.Group("/admin", mark("admin"))

			got := checked(engine, boundary)
			if test.refused == "" && got != "" || !strings.Contains(got, test.refused) {
				t.Errorf("%q, want %q", got, test.refused)
			}
		})
	}
}

// echo goes on to a catch-all from a path that has routes, none of them for the method.
func TestBoundary_Check_RefusesACatchAllThatAnswersOnTheBasePathItself(t *testing.T) {
	for name, test := range map[string]struct {
		method  string
		refused string
	}{
		"another method": {http.MethodGet, "'GET /{*rest}'"},
		"the same one":   {http.MethodPost, ""},
	} {
		t.Run(name, func(t *testing.T) {
			engine := echo.New()
			boundary := boundaryOf("api", "/v1", operation(http.MethodPost, "create", "/v1"))
			mustRegister(t, engine, boundary)
			engine.Add(test.method, "/*", page)

			got := checked(engine, boundary)
			if test.refused == "" && got != "" || !strings.Contains(got, test.refused) {
				t.Errorf("%q, want %q", got, test.refused)
			}
		})
	}
}

func TestBoundary_Check_TakesTheRoutesOfAnotherApiForNone(t *testing.T) {
	engine := echo.New()
	first := boundaryOf("first", "/v1", get("read", "/v1/tasks/{id}"))
	second := boundaryOf("second", "/v1", get("notFound", "/v1/notes/{id}"))
	mustRegister(t, engine, first, second)
	mustCheck(t, engine, first, second)

	got := mustSend(t, listen(t, engine), http.MethodGet, "/v1/notes/7", nil)
	assertAnswer(t, got, "an operation named as the 404 route", 200, "notFound")
}

func TestBoundary_Check_KeepsNoEngineAlive(t *testing.T) {
	freed := make(chan struct{}, 20)

	for range cap(freed) {
		engine := echo.New()
		boundary := boundaryOf("api", "/v1", get("read", "/v1/tasks/{id}"))
		mustRegister(t, engine, boundary)
		mustCheck(t, engine, boundary)
		runtime.AddCleanup(engine, func(struct{}) { freed <- struct{}{} }, struct{}{})
	}

	ctx, cancel := context.WithTimeout(t.Context(), 5*time.Second)
	defer cancel()

	for count := range cap(freed) {
		runtime.GC()

		select {
		case <-freed:
		case <-ctx.Done():
			t.Fatalf("%d engines freed", count)
		}
	}
}
