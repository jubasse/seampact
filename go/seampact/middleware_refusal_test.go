package seampact

import (
	"errors"
	"net/http"
	"strings"
	"testing"
	"time"
)

var errMiddleware = errors.New("the middleware's own words")

// refusingAPI declares a role for each status on GET /v1/tasks/mine, and none on POST /v1/tasks.
func refusingAPI() *API {
	unauthenticated := &ErrorContract{Code: "api.unauthenticated", Status: 401, Nature: "refused"}
	forbidden := &ErrorContract{Code: "api.forbidden", Status: 403, Nature: "refused"}
	csrfInvalid := &ErrorContract{Code: "api.csrf", Status: 403, Nature: "refused"}
	quota := &ErrorContract{Code: "tasks.quota", Status: 429, Nature: "refused", RequiredParams: []string{"limit"}}
	rateLimited := &ErrorContract{
		Code: "api.rateLimited", Status: 429, Nature: "unavailable", RequiredParams: []string{"retryAfterMs"},
		DelayHeader: &DelayHeader{Name: "Retry-After", Parameter: "retryAfterMs"},
	}

	api, _ := tasksAPI()
	api.Operations = []*Operation{
		{
			ID: "listMine", Method: http.MethodGet, ErrorFormat: problemFormat,
			Request: RequestContract{Template: "/v1/tasks/mine"},
			Errors:  []*ErrorContract{quota, forbidden},
			Refusals: []RefusalContract{
				{Role: RefusalUnauthenticated, Error: unauthenticated},
				{Role: RefusalCSRFInvalid, Error: csrfInvalid},
				{Role: RefusalForbidden, Error: forbidden},
				{Role: RefusalRateLimited, Error: rateLimited, Params: TemplateObject{Members: []TemplateMember{slotMember("retryAfterMs")}}},
			},
		},
		{
			ID: "getTask", Method: http.MethodGet, ErrorFormat: problemFormat,
			Request:  RequestContract{Template: "/v1/tasks/{taskId}"},
			Errors:   []*ErrorContract{{Code: "tasks.busy", Status: 429, Nature: "unavailable"}, forbidden},
			Refusals: []RefusalContract{{Role: RefusalCSRFInvalid, Error: csrfInvalid}},
		},
		{
			ID: "createTask", Method: http.MethodPost, ErrorFormat: problemFormat,
			Request:  RequestContract{Template: "/v1/tasks"},
			Errors:   []*ErrorContract{quota, csrfInvalid},
			Refusals: []RefusalContract{{Role: RefusalCSRFInvalid, Error: csrfInvalid}},
		},
	}

	return api
}

func TestAPI_RenderRefusal(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		name, route, retryAfter string
		status                  int
		wantCode, wantDelay     string
	}{
		{name: "a 401 by its role", route: "GET /v1/tasks/mine", status: 401, wantCode: "api.unauthenticated"},
		{name: "a 403 by its role, beside a code of its status", route: "GET /v1/tasks/mine", status: 403, wantCode: "api.forbidden"},
		{name: "a 429 with its delay", route: "GET /v1/tasks/mine", status: 429, retryAfter: "3", wantCode: "api.rateLimited", wantDelay: "3"},
		{name: "a HEAD", route: "HEAD /v1/tasks/mine", status: 401, wantCode: "api.unauthenticated"},
		{name: "a 403 by its one code", route: "POST /v1/tasks", status: 403, wantCode: "api.csrf"},
		{name: "a 429 by its one code", route: "GET /v1/tasks/7", status: 429, retryAfter: "3", wantCode: "tasks.busy", wantDelay: "3"},
		{name: "a 429 without a delay", route: "GET /v1/tasks/7", status: 429, wantCode: "tasks.busy"},
	} {
		t.Run(test.name, func(t *testing.T) {
			t.Parallel()

			method, path, _ := strings.Cut(test.route, " ")
			request := Request{Method: method, ReceivedPath: path, ReportUnexpected: func(err error, _ Failure) {
				t.Errorf("reported %v", err)
			}}

			reply, isRendered := refusingAPI().RenderRefusal(t.Context(), request, MiddlewareRefusal{
				Status: test.status, RetryAfter: test.retryAfter, Cause: errMiddleware,
			})

			if !isRendered || reply.Status != test.status || !strings.Contains(string(reply.Body), `"`+test.wantCode+`"`) {
				t.Errorf("got %d %s, want %d %s", reply.Status, reply.Body, test.status, test.wantCode)
			}

			if delay := reply.Header.Get("Retry-After"); delay != test.wantDelay {
				t.Errorf("Retry-After is %q, want %q", delay, test.wantDelay)
			}
		})
	}
}

func TestAPI_RenderRefusal_ReportsWhatItCannotWrite(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		name, route, want string
		status            int
	}{
		{"two codes", "GET /v1/tasks/7", "one of its codes api.forbidden, api.csrf", 403},
		{"no code", "GET /v1/tasks/7", "does not declare", 401},
		{"a role whose delay is missing", "GET /v1/tasks/mine", `"retryAfterMs" nothing fills`, 429},
		{"a code with a required parameter", "POST /v1/tasks", `"limit" nothing fills`, 429},
	} {
		t.Run(test.name, func(t *testing.T) {
			t.Parallel()

			var reports []reported

			method, path, _ := strings.Cut(test.route, " ")
			request := Request{Method: method, ReceivedPath: path, ReportUnexpected: func(err error, failure Failure) {
				reports = append(reports, reported{err: err, failure: failure})
			}}

			reply, isRendered := refusingAPI().RenderRefusal(t.Context(), request, MiddlewareRefusal{Status: test.status, Cause: errMiddleware})
			if !isRendered || string(reply.Body) != internalErrorBody {
				t.Errorf("got %d %s, want the api's 500", reply.Status, reply.Body)
			}

			if len(reports) != 1 {
				t.Fatalf("%d reports, want one", len(reports))
			}

			if err := reports[0].err; !strings.Contains(err.Error(), test.want) || !errors.Is(err, errMiddleware) {
				t.Errorf("reported %v, want %q and the cause", err, test.want)
			}
		})
	}
}

func TestAPI_RenderRefusal_LeavesTheRestToTheApp(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		method, path string
		status       int
	}{
		{http.MethodGet, "/v1/tasks/mine", http.StatusTeapot},
		{http.MethodGet, "/health", http.StatusUnauthorized},
		{http.MethodPut, "/v1/tasks/mine", http.StatusUnauthorized},
	} {
		request := Request{Method: test.method, ReceivedPath: test.path}
		if _, isRendered := refusingAPI().RenderRefusal(t.Context(), request, MiddlewareRefusal{Status: test.status}); isRendered {
			t.Errorf("%s %s with a %d is rendered", test.method, test.path, test.status)
		}
	}
}

func TestDelayOf(t *testing.T) {
	t.Parallel()

	now := time.Date(2026, time.December, 26, 9, 0, 0, 0, time.UTC)

	for text, want := range map[string]int64{
		"0":                                0,
		" 12 ":                             12_000,
		"9999999999999999999999":           maxSafeInteger / 1000 * 1000,
		"Sat, 26 Dec 2026 09:00:05 GMT":    5_000,
		"Sat, 26 Dec 2026 08:00:00 GMT":    0,
		"Saturday, 26-Dec-26 09:01:00 GMT": 60_000,
		"Sat Dec 26 09:00:01 2026":         1_000,
		"":                                 -1,
		"+5":                               -1,
		"-5":                               -1,
		"1.5":                              -1,
		"soon":                             -1,
		"Sat, 31 Feb 2026 09:00:05 GMT":    -1,
	} {
		got, isDelay := delayOf(text, now)
		if isDelay != (want >= 0) || isDelay && got != want {
			t.Errorf("delayOf(%q) = %d, %v, want %d", text, got, isDelay, want)
		}
	}
}
