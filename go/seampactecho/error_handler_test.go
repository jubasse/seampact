package seampactecho_test

import (
	"errors"
	"net/http"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/jubasse/seampact/go/seampactecho"
	"github.com/labstack/echo/v5"
)

func TestBoundary_ErrorHandler_AnswersAnUnservedMethodWithTheNotFoundOfTheContract(t *testing.T) {
	engine := echo.New()
	boundary := boundaryOf("api", "/v1", get("read", "/v1/tasks/{id}"))
	wrap(engine, boundary)

	server := serve(t, boundary, engine)

	got := mustSend(t, server, http.MethodDelete, "/v1/tasks/7", nil)
	assertAnswer(t, got, "DELETE", 404, notFoundOf("api"))

	if allow := got.header.Get("Allow"); allow != "OPTIONS, GET, HEAD" {
		t.Errorf("Allow %q", allow)
	}

	got = mustSend(t, server, http.MethodOptions, "/v1/tasks/7", nil)
	if allow := got.header.Get("Allow"); got.status != 204 || allow != "OPTIONS, GET, HEAD" {
		t.Errorf("OPTIONS: %d, Allow %q", got.status, allow)
	}
}

func TestBoundary_ErrorHandler_LeavesTheRestToEchoWithoutANext(t *testing.T) {
	engine := echo.New()
	boundary := boundaryOf("api", "/v1", get("read", "/v1/tasks/{id}"))
	engine.HTTPErrorHandler = boundary.ErrorHandler(nil)
	engine.GET("/teapot", func(*echo.Context) error { return echo.NewHTTPError(http.StatusTeapot, "short") })

	server := serve(t, boundary, engine)
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/v1/unknown", nil), "under", 404, notFoundOf("api"))
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/about", nil), "elsewhere", 404, `{"message":"Not Found"}`)
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/teapot", nil), "another status", 418, `{"message":"short"}`)
}

func TestBoundary_ErrorHandler_LeavesTheErrorsOfAnAppRouteToNext(t *testing.T) {
	routes := routesOf(get("read", "/v1/tasks/{id}"))
	api := apiOf("api", "/v1", routes...)
	api.FrameworkRoutes = []seampact.FrameworkRoute{{Method: http.MethodGet, Path: "/v1/docs/*"}}

	engine := echo.New()
	boundary := seampactecho.New(api, routes, seampactecho.Settings{})
	wrap(engine, boundary)
	engine.GET("/v1/docs/:status", func(c *echo.Context) error {
		if c.Param("status") == "404" {
			return echo.ErrNotFound
		}

		return echo.ErrUnauthorized
	})

	server := serve(t, boundary, engine)
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/v1/docs/404", nil), "404", 404, `{"message":"Not Found"}`)
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/v1/docs/401", nil), "401", 401, `{"message":"Unauthorized"}`)
}

func TestBoundary_ErrorHandler_AnswersEachApiItsOwnNotFound(t *testing.T) {
	engine := echo.New()
	first := boundaryOf("first", "/v1", get("tasks", "/v1/tasks/{id}"))
	second := boundaryOf("second", "/v2", get("notes", "/v2/notes/{id}"))
	third := boundaryOf("third", "/shared", get("one", "/shared/one"))
	fourth := boundaryOf("fourth", "/shared", get("two", "/shared/two"))
	mustRegister(t, engine, first, second, third, fourth)
	engine.GET("/*", page)
	wrap(engine, first, second, third, fourth)
	mustCheck(t, engine, first, second, third, fourth)

	server := listen(t, engine)

	for path, want := range map[string]struct {
		status int
		body   string
	}{
		"/v1/unknown":     {404, notFoundOf("first")},
		"/v2/unknown":     {404, notFoundOf("second")},
		"/shared/one":     {200, "one"},
		"/shared/two":     {200, "two"},
		"/shared/unknown": {404, `{"message":"Not Found"}`},
		"/about":          {200, "app page"},
	} {
		assertAnswer(t, mustSend(t, server, http.MethodGet, path, nil), path, want.status, want.body)
	}
}

func refusalCode(role seampact.RefusalRole, code string, status int) seampact.RefusalContract {
	return seampact.RefusalContract{Role: role, Error: &seampact.ErrorContract{Code: code, Status: status, Nature: "refused"}}
}

func TestBoundary_ErrorHandler_GivesTheRefusalOfAMiddlewareTheFormatOfTheApi(t *testing.T) {
	read := get("read", "/v1/tasks/{id}")
	read.Refusals = []seampact.RefusalContract{
		refusalCode(seampact.RefusalUnauthenticated, "auth.unauthenticated", 401),
		refusalCode(seampact.RefusalForbidden, "auth.forbidden", 403),
	}

	// The body of a 429 carries the delay that the middleware gave in its header.
	limited := refusalCode(seampact.RefusalRateLimited, "api.rate_limited", 429)
	limited.Params = seampact.TemplateObject{Members: []seampact.TemplateMember{
		{Name: seampact.TemplateText("retryAfterMs"), Value: seampact.TemplateSlot{Slot: "retryAfterMs"}},
	}}
	limited.Error.RequiredParams = []string{"retryAfterMs"}
	read.Refusals = append(read.Refusals, limited)

	seen := &reports{}
	engine := echo.New()
	boundary := unchecked(seen.settings(), routesOf(read)...)
	wrap(engine, boundary)

	server := serve(t, boundary, engine, func(echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			switch c.Request().Header.Get("Refuse") {
			case "401":
				return echo.ErrUnauthorized
			case "403":
				return echo.ErrForbidden.Wrap(errors.New("no role"))
			case "429":
				c.Response().Header().Set("Retry-After", "7")

				return echo.ErrTooManyRequests
			default:
				return echo.NewHTTPError(http.StatusTooManyRequests, "no delay").Wrap(errors.New("the limiter's own"))
			}
		}
	})

	for refused, want := range map[string]struct {
		status int
		body   string
	}{
		"401": {401, `{"code":"auth.unauthenticated"}`},
		"403": {403, `{"code":"auth.forbidden"}`},
		"429": {429, `{"code":"api.rate_limited"}`},
	} {
		got := mustSend(t, server, http.MethodGet, "/v1/tasks/7", nil, "Refuse: "+refused)
		assertAnswer(t, got, refused, want.status, want.body)
	}

	if seen.all() != "" {
		t.Errorf("reported %q", seen.all())
	}

	// Without the delay its code needs, the 429 is the api's 500, and the report holds its cause.
	got := mustSend(t, server, http.MethodGet, "/v1/tasks/7", nil)
	assertAnswer(t, got, "no delay", 500, `{"code":"api.internal"}`)

	if all := seen.all(); !strings.Contains(all, "retryAfterMs") || !strings.Contains(all, "the limiter's own") {
		t.Errorf("reported %q", all)
	}

	got = mustSend(t, server, http.MethodGet, "/about", nil, "Refuse: 401")
	assertAnswer(t, got, "elsewhere", 401, `{"message":"Unauthorized"}`)
}

func TestBoundary_ErrorHandler_LeavesAWrittenReplyAsItIs(t *testing.T) {
	engine := echo.New()
	boundary := boundaryOf("api", "/v1", get("read", "/v1/tasks/{id}"))
	wrap(engine, boundary)

	server := serve(t, boundary, engine, func(echo.HandlerFunc) echo.HandlerFunc {
		return func(c *echo.Context) error {
			return errors.Join(c.String(http.StatusAccepted, "written"), echo.ErrNotFound)
		}
	})
	assertAnswer(t, mustSend(t, server, http.MethodGet, "/v1/unknown", nil), "written", 202, "written")
}
