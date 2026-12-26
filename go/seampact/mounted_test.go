package seampact

import (
	"net/http"
	"slices"
	"strings"
	"testing"
)

func apiOn(id string, basePaths []string, routes ...string) *API {
	api := &API{ID: id, BasePaths: basePaths}

	for _, route := range routes {
		method, template, _ := strings.Cut(route, " ")
		api.Operations = append(api.Operations, &Operation{Method: method, Request: RequestContract{Template: template}})
	}

	return api
}

func TestMounted_MethodsAt(t *testing.T) {
	t.Parallel()

	tasks := apiOn("tasks", []string{"/v1"}, "GET /v1/tasks/{taskId}", "PATCH /v1/tasks/{taskId}", "POST /v1/tasks")
	admin := apiOn("admin", []string{"/v1"}, "DELETE /v1/tasks/{id}", "GET /v1/tasks/{id}")
	mounted := Mounted{apis: []*API{tasks, admin}}

	for path, want := range map[string][]string{
		"/v1/tasks/7":    {http.MethodDelete, http.MethodGet, http.MethodHead, http.MethodPatch},
		"/v1/tasks/a%2F": {http.MethodDelete, http.MethodGet, http.MethodHead, http.MethodPatch},
		"/v1/tasks":      {http.MethodPost},
		"/v1/tasks/":     nil,
		"/v1/users":      nil,
	} {
		if got := mounted.MethodsAt(path); !slices.Equal(got, want) {
			t.Errorf("MethodsAt(%q) = %v, want %v", path, got, want)
		}

		if got := tasks.Matches(path); got != (want != nil) {
			t.Errorf("Matches(%q) = %v", path, got)
		}
	}
}

func TestMounted_Answers(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		name      string
		basePaths []string
		others    []string
		path      string
		want      bool
	}{
		{"the base path itself", []string{"/v1"}, nil, "/v1", true},
		{"a path under it", []string{"/v1"}, nil, "/v1/none", true},
		{"a longer first segment", []string{"/v1"}, nil, "/v10/none", false},
		{"the second base path", []string{"/v1", "/v2"}, nil, "/v2/none", true},
		{"the root as a slash", []string{"/"}, nil, "/none", true},
		{"the root as an empty text", []string{""}, nil, "/none", true},
		{"the root's own path", []string{"/"}, nil, "/", true},
		{"a base path another api claims", []string{"/v1"}, []string{"/v1"}, "/v1/none", false},
		{"another api's base path beside it", []string{"/v1"}, []string{"/v2"}, "/v1/none", true},
		{"another api at the root", []string{"/v1"}, []string{"/"}, "/v1/none", false},
	} {
		t.Run(test.name, func(t *testing.T) {
			t.Parallel()

			api := apiOn("tasks", test.basePaths)
			mounted := Mounted{apis: []*API{api, apiOn("other", test.others)}}

			if got := mounted.Answers(api, test.path); got != test.want {
				t.Errorf("Answers(%q) = %v, want %v", test.path, got, test.want)
			}
		})
	}
}

func TestAPI_MountedUnder(t *testing.T) {
	t.Parallel()

	asWritten := func(path string) string { return path }

	for _, test := range []struct {
		name      string
		basePaths []string
		prefix    string
		want      bool
	}{
		{"no prefix", []string{"/api/v1"}, "", true},
		{"the root", []string{"/api/v1"}, "/", true},
		{"the first segment", []string{"/api/v1", "/api/v2"}, "/api", true},
		{"the whole base path", []string{"/api/v1"}, "/api/v1", true},
		{"half a segment", []string{"/api/v1"}, "/api/v", false},
		{"more than the base path", []string{"/api"}, "/api/v1", false},
		{"one base path of two", []string{"/api/v1", "/public"}, "/api", false},
		{"a root api under a prefix", []string{"/"}, "/api", false},
	} {
		t.Run(test.name, func(t *testing.T) {
			t.Parallel()

			if got := apiOn("tasks", test.basePaths).MountedUnder(test.prefix, asWritten); got != test.want {
				t.Errorf("MountedUnder(%q) = %v, want %v", test.prefix, got, test.want)
			}
		})
	}

	upper := apiOn("tasks", []string{"/api/v1"}).MountedUnder("/API", strings.ToUpper)
	if !upper {
		t.Error("the base path is not compared as the framework writes it")
	}
}
