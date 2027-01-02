package seampactecho_test

import (
	"compress/gzip"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/jubasse/seampact/go/seampactecho"
	"github.com/labstack/echo/v5"
)

const acceptGzip = "Accept-Encoding: gzip"

var errorFormat = &seampact.ErrorFormat{
	Media: "application/json",
	Body: seampact.TemplateObject{Members: []seampact.TemplateMember{
		{Name: seampact.TemplateText("code"), Value: seampact.TemplateSlot{Slot: "code"}},
	}},
}

func operation(method, id, template string) *seampact.Operation {
	return &seampact.Operation{
		ID:          id,
		Method:      method,
		Request:     seampact.RequestContract{Template: template},
		ErrorFormat: errorFormat,
	}
}

func get(id, template string) *seampact.Operation { return operation(http.MethodGet, id, template) }

func answering(body string) seampactecho.Steps {
	return func(*echo.Context, *seampact.Exchange) (seampact.StoredResponse, error) {
		header := http.Header{"Content-Type": {"text/plain"}}

		return seampact.StoredResponse{Status: http.StatusOK, Header: header, Body: []byte(body)}, nil
	}
}

// reports are the unexpected errors of a boundary.
type reports struct {
	mutex  sync.Mutex
	errors []string
}

func (r *reports) settings() seampactecho.Settings {
	return seampactecho.Settings{OnUnexpectedError: func(_ *echo.Context, err error, _ seampact.Failure) {
		r.mutex.Lock()
		defer r.mutex.Unlock()

		r.errors = append(r.errors, err.Error())
	}}
}

func (r *reports) all() string {
	r.mutex.Lock()
	defer r.mutex.Unlock()

	return strings.Join(r.errors, "\n")
}

// apiOf is an api under one base path, whose 404 has the code <id>.not_found.
func apiOf(id, base string, routes ...seampactecho.Route) *seampact.API {
	api := &seampact.API{
		ID:            id,
		BasePaths:     []string{base},
		ErrorFormat:   errorFormat,
		InternalError: &seampact.ErrorContract{Code: "api.internal", Status: 500, Nature: "failed"},
		NotFound:      &seampact.ErrorContract{Code: id + ".not_found", Status: 404, Nature: "refused"},
	}

	for _, route := range routes {
		api.Operations = append(api.Operations, route.Operation)
	}

	return api
}

// boundaryOf is a boundary whose operations answer their own id.
func boundaryOf(id, base string, operations ...*seampact.Operation) *seampactecho.Boundary {
	routes := routesOf(operations...)

	return seampactecho.New(apiOf(id, base, routes...), routes, seampactecho.Settings{})
}

func routesOf(operations ...*seampact.Operation) []seampactecho.Route {
	var routes []seampactecho.Route

	for _, each := range operations {
		routes = append(routes, seampactecho.Route{Operation: each, Steps: answering(each.ID)})
	}

	return routes
}

// unchecked is a boundary of an api under /v1 whose Check has not run.
func unchecked(settings seampactecho.Settings, routes ...seampactecho.Route) *seampactecho.Boundary {
	return seampactecho.New(apiOf("api", "/v1", routes...), routes, settings)
}

func mustRegister(t *testing.T, router seampactecho.Router, boundaries ...*seampactecho.Boundary) {
	t.Helper()

	for _, each := range boundaries {
		if err := each.Register(router); err != nil {
			t.Fatal(err)
		}
	}
}

func mustCheck(t *testing.T, engine *echo.Echo, boundaries ...*seampactecho.Boundary) {
	t.Helper()

	for _, each := range boundaries {
		if err := each.Check(engine); err != nil {
			t.Fatal(err)
		}
	}
}

// wrap gives the error handler of the engine the wrapper of each api.
func wrap(engine *echo.Echo, boundaries ...*seampactecho.Boundary) {
	for _, each := range boundaries {
		engine.HTTPErrorHandler = each.ErrorHandler(engine.HTTPErrorHandler)
	}
}

// serve registers and checks the boundary on the engine, behind the middleware of the app.
func serve(
	t *testing.T, boundary *seampactecho.Boundary, engine *echo.Echo, middleware ...echo.MiddlewareFunc,
) *httptest.Server {
	t.Helper()

	engine.Use(middleware...)

	mustRegister(t, engine, boundary)
	mustCheck(t, engine, boundary)

	return listen(t, engine)
}

func listen(t *testing.T, handler http.Handler) *httptest.Server {
	t.Helper()

	server := httptest.NewServer(handler)
	t.Cleanup(server.Close)

	return server
}

type answer struct {
	status int
	header http.Header
	body   string
}

// send reads the reply as sent: the client does not decompress it by itself.
func send(
	t *testing.T, server *httptest.Server, method, path string, body io.Reader, headers ...string,
) (answer, error) {
	t.Helper()

	request, err := http.NewRequestWithContext(t.Context(), method, server.URL+path, body)
	if err != nil {
		t.Fatal(err)
	}

	for _, header := range headers {
		name, value, _ := strings.Cut(header, ": ")
		request.Header.Add(name, value)
	}

	client := &http.Client{Transport: &http.Transport{DisableCompression: true, DisableKeepAlives: true}}

	response, err := client.Do(request)
	if err != nil {
		return answer{}, err
	}

	defer func() { _ = response.Body.Close() }()

	read, err := io.ReadAll(response.Body)

	return answer{status: response.StatusCode, header: response.Header, body: string(read)}, err
}

func mustSend(
	t *testing.T, server *httptest.Server, method, path string, body io.Reader, headers ...string,
) answer {
	t.Helper()

	got, err := send(t, server, method, path, body, headers...)
	if err != nil {
		t.Fatalf("%s %s: %v", method, path, err)
	}

	return got
}

// plain is the body of a reply, decompressed.
func plain(t *testing.T, got answer) string {
	t.Helper()

	if got.header.Get("Content-Encoding") != "gzip" {
		return got.body
	}

	reader, err := gzip.NewReader(strings.NewReader(got.body))
	if err != nil {
		t.Fatal(err)
	}

	read, err := io.ReadAll(reader)
	if err != nil {
		t.Fatal(err)
	}

	return string(read)
}
