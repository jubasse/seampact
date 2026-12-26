package seampact

import (
	"encoding/json/v2"
	"os"
	"slices"
	"strings"
	"testing"
)

func TestFrameworkRoute_AllowsAsTheOtherServers(t *testing.T) {
	t.Parallel()

	content, err := os.ReadFile("../../fixtures/vectors/framework-route-patterns.json")
	if err != nil {
		t.Fatal(err)
	}

	var file struct {
		Vectors []struct {
			Name    string `json:"name"`
			Allowed string `json:"allowed"`
			Route   string `json:"route"`
			Allows  bool   `json:"allows"`
		} `json:"vectors"`
	}

	if err := json.Unmarshal(content, &file); err != nil {
		t.Fatal(err)
	}

	if len(file.Vectors) == 0 {
		t.Fatal("the file has no vector")
	}

	for _, vector := range file.Vectors {
		t.Run(vector.Name, func(t *testing.T) {
			t.Parallel()

			entry := FrameworkRoute{Path: vector.Allowed}
			if got := entry.allows(FrameworkRoute{Method: "GET", Path: vector.Route}); got != vector.Allows {
				t.Errorf("%q over %q = %v, want %v", vector.Allowed, vector.Route, got, vector.Allows)
			}
		})
	}
}

func TestSegmentMatches(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		pattern, segment string
		want             bool
	}{
		{"a*b*c", "abc", true},
		{"a*b*c", "a-b-b-c", true},
		{"a*b*c", "ac", false},
		{"ab*ba", "aba", false},
		{"*x*x*", "axb", false},
		{"*x*x*", "axbx", true},
		{"file-*", "file-{*rest}", false},
		{"file-*", "file-{id}", true},
	} {
		if got := segmentMatches(test.pattern, test.segment); got != test.want {
			t.Errorf("%q over %q = %v, want %v", test.pattern, test.segment, got, test.want)
		}
	}

	if !segmentsMatch(slices.Repeat([]string{anySegments, "a"}, 200), slices.Repeat([]string{"a"}, 400)) {
		t.Error("many ** do not match")
	}
}

func TestAPI_CheckRoutes(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		name      string
		check     FrameworkRouteCheck
		basePaths []string
		allowed   []FrameworkRoute
		routes    string
		want      string
	}{
		{name: "a route elsewhere", routes: "GET /health"},
		{name: "a route under the base path", routes: "GET /api/v1/health", want: "'GET /api/v1/health'"},
		{name: "a route on the base path", routes: "POST /api/v1", want: "'POST /api/v1'"},
		{name: "a route above it", routes: "GET /api"},
		{name: "a longer segment", routes: "GET /api/v10/x"},
		{name: "another case", routes: "GET /API/V1/x", want: "'GET /API/V1/x'"},
		{name: "an escaped letter", routes: "GET /%61pi/v1/x", want: "'GET /%61pi/v1/x'"},
		{name: "a parameter over the base path", routes: "GET /api/{version}", want: "'GET /api/{version}'"},
		{name: "a parameter too short", routes: "GET /{page}"},
		{name: "a catch-all", routes: "GET /{*page}", want: "'GET /{*page}'"},
		{name: "a catch-all elsewhere", routes: "GET /static/{*file}"},
		{name: "a root api", basePaths: []string{"/"}, routes: "GET /health", want: "'GET /health'"},
		{name: "a second base path", basePaths: []string{"/a", "/b"}, routes: "GET /b/x", want: "'GET /b/x'"},
		{name: "strict", check: FrameworkRoutesStrict, routes: "GET /health", want: "'GET /health'"},
		{name: "off", check: FrameworkRoutesOff, routes: "GET /api/v1/health"},
		{name: "every method", routes: " /api/v1/x", want: "'ALL /api/v1/x'"},
		{name: "each once", routes: "GET /api/v1/x,GET /api/v1/x,PUT /api/v1/x", want: "'GET /api/v1/x', 'PUT /api/v1/x'"},
		{name: "a HEAD before its GET", routes: "HEAD /api/v1/x,GET /api/v1/x", want: "'GET /api/v1/x'"},
		{name: "a HEAD alone", routes: "HEAD /api/v1/x", want: "'HEAD /api/v1/x'"},
		{
			name: "an allowed method", allowed: []FrameworkRoute{{Method: "GET", Path: "/api/v1/*"}},
			routes: "GET /api/v1/x,HEAD /api/v1/x,POST /api/v1/x, /api/v1/x", want: "'POST /api/v1/x', 'ALL /api/v1/x'",
		},
		{
			name: "every method allowed", allowed: []FrameworkRoute{{Path: "/api/v1/docs/**"}},
			routes: "GET /api/v1/docs,POST /api/v1/docs/{*rest}, /api/v1/docs/x",
		},
	} {
		t.Run(test.name, func(t *testing.T) {
			t.Parallel()

			api := &API{ID: "tasks", BasePaths: []string{"/api/v1"}, FrameworkRouteCheck: test.check, FrameworkRoutes: test.allowed}
			if test.basePaths != nil {
				api.BasePaths = test.basePaths
			}

			var routes []FrameworkRoute

			for route := range strings.SplitSeq(test.routes, ",") {
				method, path, _ := strings.Cut(route, " ")
				routes = append(routes, FrameworkRoute{Method: method, Path: path})
			}

			assertUnlisted(t, api.CheckRoutes(routes), test.want)
		})
	}
}

func assertUnlisted(t *testing.T, err error, want string) {
	t.Helper()

	if want == "" {
		if err != nil {
			t.Errorf("refused: %v", err)
		}

		return
	}

	if err == nil || !strings.Contains(err.Error(), "allow-listed: "+want+"; ") {
		t.Errorf("got %v, want the routes %s", err, want)
	}
}
