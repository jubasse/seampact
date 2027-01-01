package familytest_test

import (
	"context"
	"encoding/json/v2"
	"net/http"
	"slices"
	"strings"
	"testing"
	"time"

	calls "github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

// The rules, the pointers and the order below are those the Node boundary gave for the same requests, but for the
// proof beside a union, which the Node generators cannot write.

const (
	someID         = "00000000-0000-4000-8000-000000000000"
	goodUpdate     = `{"title":"Ship","state":"done","effort":3,"expectedVersion":2,"reauthToken":"p"}`
	searchedQuery  = "count=2&labels=a&labels=b&since=2026-01-01T00%3A00%3A00Z&token=t"
	taskPath       = "/v1/channels/" + someID + "/tasks/" + someID
	searchTaskPath = "/v1/channels/" + someID + "/tasks/search"
)

// sentRequest is a request on a generated operation. A body left empty is not sent.
type sentRequest struct {
	path    string
	query   string
	headers map[string]string
	body    string
}

func writeHeaders() map[string]string {
	return map[string]string{
		"Content-Type":    "application/json",
		"Authorization":   "Bearer t",
		"X-Csrf-Token":    "c",
		"Idempotency-Key": "k-1",
	}
}

func textParameters(names ...string) []seampact.Parameter {
	parameters := make([]seampact.Parameter, len(names))
	for index, name := range names {
		parameters[index] = seampact.Parameter{Name: name}
	}

	return parameters
}

func writeContract(template string) seampact.RequestContract {
	return seampact.RequestContract{
		Template: template,
		Path:     textParameters("channelId", "taskId"),
		Headers:  textParameters("authorization", "x-csrf-token", "idempotency-key"),
		Body:     &seampact.BodyContract{Media: "application/json", LimitBytes: 1 << 20},
	}
}

var (
	updateContract  = writeContract("/v1/channels/{channelId}/tasks/{taskId}")
	archiveContract = writeContract("/v1/channels/{channelId}/tasks/{taskId}/archive")
	searchContract  = seampact.RequestContract{
		Template: "/v1/channels/{channelId}/tasks/search",
		Path:     textParameters("channelId"),
		Query: []seampact.Parameter{
			{Name: "count", Scalar: seampact.ScalarNumber},
			{Name: "labels", List: seampact.RepeatedList},
			{Name: "since"},
			{Name: "note"},
			{Name: "token"},
		},
		Headers: textParameters("authorization", "x-csrf-token"),
		Body:    &seampact.BodyContract{Media: "application/json", LimitBytes: 1 << 20},
	}
)

// serveInput reads a request with read, and answers its issues or nothing more than a 200.
func serveInput[T any](
	t *testing.T,
	contract seampact.RequestContract,
	read func(*seampact.Exchange, *seampact.Issues) T,
	sent sentRequest,
) (T, seampact.StoredResponse) {
	t.Helper()

	api, operation := refusingAPI("readInput", http.MethodPost, contract)
	header := http.Header{}

	for name, value := range sent.headers {
		header.Set(name, value)
	}

	request := seampact.Request{
		Method:       http.MethodPost,
		ReceivedPath: sent.path,
		RawQuery:     sent.query,
		Header:       header,
		ReportUnexpected: func(err error, _ seampact.Failure) {
			t.Errorf("request %+v: %v", sent, err)
		},
	}

	if sent.body != "" {
		request.ContentLength = int64(len(sent.body))
		request.Body = strings.NewReader(sent.body)
	}

	var input T

	outcome := seampact.Serve(func() context.Context { return t.Context() }, api, operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) {
			var issues seampact.Issues

			input = read(x, &issues)
			if issues.Any() {
				return seampact.StoredResponse{}, x.Invalid(&issues)
			}

			return x.Reply(seampact.Reply{Status: http.StatusOK, Body: true})
		})

	return input, outcome.Response
}

func expectAccepted[T any](
	t *testing.T,
	contract seampact.RequestContract,
	read func(*seampact.Exchange, *seampact.Issues) T,
	sent sentRequest,
) T {
	t.Helper()

	input, response := serveInput(t, contract, read, sent)
	if response.Status != http.StatusOK {
		t.Fatalf("request %+v\nanswered %d %s", sent, response.Status, response.Body)
	}

	return input
}

// expectRefused compares the issues of a request with want, each written as its part, its pointer and its rule.
func expectRefused[T any](
	t *testing.T,
	contract seampact.RequestContract,
	read func(*seampact.Exchange, *seampact.Issues) T,
	sent sentRequest,
	want ...readIssue,
) {
	t.Helper()

	_, response := serveInput(t, contract, read, sent)

	var refused struct {
		Issues []readIssue `json:"issues"`
	}

	if err := json.Unmarshal(response.Body, &refused); err != nil {
		t.Fatalf("request %+v answered %d %s: %v", sent, response.Status, response.Body, err)
	}

	if response.Status != http.StatusBadRequest || !slices.Equal(refused.Issues, want) {
		t.Errorf("request %+v\nanswered %d %v\nwant %v", sent, response.Status, refused.Issues, want)
	}
}

func inPath(pointer, rule string) readIssue   { return readIssue{"path", pointer, rule} }
func inQuery(pointer, rule string) readIssue  { return readIssue{"query", pointer, rule} }
func inHeader(pointer, rule string) readIssue { return readIssue{"header", pointer, rule} }
func inBody(pointer, rule string) readIssue   { return readIssue{"body", pointer, rule} }

func encoded(t *testing.T, value any) string {
	t.Helper()

	text, err := json.Marshal(value, json.Deterministic(true))
	if err != nil {
		t.Fatal(err)
	}

	return string(text)
}

func TestInputs_UpdateAccepted(t *testing.T) {
	sent := sentRequest{path: taskPath, headers: writeHeaders(), body: goodUpdate}
	sent.headers["X-Other"] = "1"

	input := expectAccepted(t, updateContract, calls.ReadUpdateTaskInput, sent)

	if input.Path != (calls.UpdateTaskPath{ChannelID: someID, TaskID: someID}) || input.Headers.IdempotencyKey != "k-1" {
		t.Errorf("path %+v, headers %+v", input.Path, input.Headers)
	}

	// The proof is checked and kept nowhere.
	if body := encoded(t, input.Body); body != `{"title":"Ship","state":"done","effort":3,"expectedVersion":2}` {
		t.Errorf("body %s", body)
	}
}

func TestInputs_UpdateEveryPartAtOnce(t *testing.T) {
	sent := sentRequest{
		path:    "/v1/channels/x/tasks/y",
		query:   "extra=1&other=2",
		headers: map[string]string{"Content-Type": "application/json"},
		body:    `{"zz":1,"title":"","effort":-1,"expectedVersion":0,"reauthToken":""}`,
	}

	expectRefused(t, updateContract, calls.ReadUpdateTaskInput, sent,
		inPath("/channelId", "format"), inPath("/taskId", "format"),
		inQuery("/extra", "unknownKeys"), inQuery("/other", "unknownKeys"),
		inHeader("/idempotency-key", "required"),
		inBody("/title", "minLength"), inBody("/effort", "minimum"), inBody("/expectedVersion", "minimum"),
		inBody("/reauthToken", "minLength"), inBody("/zz", "unknownKeys"))
}

func TestInputs_UpdateBodyAndProof(t *testing.T) {
	for _, row := range []struct {
		body string
		want []readIssue
	}{
		{"", []readIssue{inBody("", "required")}},
		{`[1]`, []readIssue{inBody("", "type")}},
		{`null`, []readIssue{inBody("", "type")}},
		{`{"expectedVersion":1}`, []readIssue{inBody("/reauthToken", "required")}},
		{`{"expectedVersion":1,"reauthToken":1}`, []readIssue{inBody("/reauthToken", "type")}},
		{`{"expectedVersion":1,"reauthToken":null}`, []readIssue{inBody("/reauthToken", "type")}},
		{
			`{"expectedVersion":1,"reauthToken":"` + strings.Repeat("p", 513) + `"}`,
			[]readIssue{inBody("/reauthToken", "maxLength")},
		},
		{
			`{"zz":1,"expectedVersion":1,"reauthToken":"","yy":2}`,
			[]readIssue{inBody("/reauthToken", "minLength"), inBody("/zz", "unknownKeys"), inBody("/yy", "unknownKeys")},
		},
	} {
		sent := sentRequest{path: taskPath, headers: writeHeaders(), body: row.body}

		expectRefused(t, updateContract, calls.ReadUpdateTaskInput, sent, row.want...)
	}
}

func TestInputs_ProofBesideAUnion(t *testing.T) {
	send := func(body string) sentRequest {
		return sentRequest{path: taskPath + "/archive", headers: writeHeaders(), body: body}
	}

	input := expectAccepted(t, archiveContract, calls.ReadArchiveTaskInput,
		send(`{"kind":"archive","reason":"old","expectedVersion":1,"reauthToken":"p"}`))

	if variant, isArchive := input.Body.(schemas.ArchivalArchiveVariant); !isArchive || variant.Value.Reason != "old" {
		t.Errorf("body %#v", input.Body)
	}

	// The tag and the proof are unknown to neither variant.
	expectRefused(t, archiveContract, calls.ReadArchiveTaskInput,
		send(`{"kind":"assign","zz":1,"userId":"x","reauthToken":""}`),
		inBody("/userId", "format"), inBody("/reauthToken", "minLength"), inBody("/zz", "unknownKeys"))
	expectRefused(t, archiveContract, calls.ReadArchiveTaskInput, send(`{"kind":"other","reauthToken":""}`),
		inBody("/kind", "oneOf"), inBody("/reauthToken", "minLength"))
}

func TestInputs_SearchAccepted(t *testing.T) {
	sent := sentRequest{
		path:    searchTaskPath,
		query:   searchedQuery,
		headers: map[string]string{"Content-Type": "application/json"},
		body:    `{"text":"x","states":["open"]}`,
	}

	input := expectAccepted(t, searchContract, calls.ReadSearchTasksInput, sent)
	query := input.Query
	since := time.Date(2026, time.January, 1, 0, 0, 0, 0, time.UTC)

	if input.Path.ChannelID != someID || query.Count != 2 || !slices.Equal(query.Labels, []string{"a", "b"}) ||
		query.Since == nil || !query.Since.Equal(since) || query.Token != "t" {
		t.Errorf("path %+v, query %+v", input.Path, query)
	}

	if body := encoded(t, input.Body); body != `{"text":"x","states":["open"]}` {
		t.Errorf("body %s", body)
	}
}

func TestInputs_SearchRefused(t *testing.T) {
	jsonContent := map[string]string{"Content-Type": "application/json"}
	search := func(query, body string) sentRequest {
		return sentRequest{path: searchTaskPath, query: query, headers: jsonContent, body: body}
	}
	refused := func(sent sentRequest, want ...readIssue) {
		t.Helper()

		expectRefused(t, searchContract, calls.ReadSearchTasksInput, sent, want...)
	}

	everyPart := search("extra=1&count=two&since=nope",
		`{"zz":1,"text":"`+strings.Repeat("t", 201)+`","states":["nope"]}`)
	everyPart.path = "/v1/channels/x/tasks/search"

	refused(everyPart,
		inPath("/channelId", "format"),
		inQuery("/count", "type"), inQuery("/since", "format"), inQuery("/token", "required"),
		inQuery("/extra", "unknownKeys"),
		inBody("/text", "maxLength"), inBody("/states/0", "enum"), inBody("/zz", "unknownKeys"))
	refused(search("count=1&token=t&page=2", `{}`), inQuery("/page", "unknownKeys"))
	refused(search("count=1&count=2&token=a&token=b", `{}`), inQuery("/count", "type"), inQuery("/token", "type"))
	refused(search("", `{}`), inQuery("/count", "required"), inQuery("/token", "required"))
	refused(sentRequest{path: searchTaskPath, query: "count=1&token=t"}, inBody("", "required"))
}

// checkedPrincipal answers a request once the principal a hook would return passed its check.
func checkedPrincipal(t *testing.T, vet func(seampact.Cursor), principal any) (seampact.StoredResponse, []error) {
	t.Helper()

	api, operation := refusingAPI("readPrincipal", http.MethodGet, seampact.RequestContract{Template: "/me"})
	identity := seampact.IdentityContract{ID: "user"}

	var reported []error

	request := seampact.Request{
		Method:       http.MethodGet,
		ReceivedPath: "/me",
		Header:       http.Header{},
		ReportUnexpected: func(err error, _ seampact.Failure) {
			reported = append(reported, err)
		},
	}

	outcome := seampact.Serve(func() context.Context { return t.Context() }, api, operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) {
			if err := identity.CheckPrincipal(principal, vet); err != nil {
				return seampact.StoredResponse{}, err
			}

			return x.Reply(seampact.Reply{Status: http.StatusOK, Body: true})
		})

	return outcome.Response, reported
}

func TestInputs_PrincipalWithAnEmptyVariant(t *testing.T) {
	for name, visitor := range map[string]map[string]any{
		"alone":                  {"kind": "visitor"},
		"with an unknown member": {"kind": "visitor", "extra": 1},
	} {
		principal := map[string]any{"account": "a", "kind": visitor}
		response, reported := checkedPrincipal(t, calls.VetWebhookCaller, principal)

		if response.Status != http.StatusOK || len(reported) != 0 {
			t.Errorf("%s: answered %d %s, reported %v", name, response.Status, response.Body, reported)
		}
	}

	response, reported := checkedPrincipal(t, calls.VetWebhookCaller, map[string]any{"account": "a", "kind": "visitor"})
	if response.Status != http.StatusInternalServerError || len(reported) != 1 {
		t.Errorf("a variant that is no object answered %d %s, reported %v", response.Status, response.Body, reported)
	}
}

func TestInputs_Principal(t *testing.T) {
	response, reported := checkedPrincipal(t, calls.VetUserPrincipal, map[string]any{"userId": someID, "deputyId": nil, "extra": 1})
	if response.Status != http.StatusOK || len(reported) != 0 {
		t.Errorf("answered %d %s, reported %v", response.Status, response.Body, reported)
	}

	for _, principal := range []map[string]any{{"userId": "secret-value"}, {}} {
		response, reported = checkedPrincipal(t, calls.VetUserPrincipal, principal)

		if response.Status != http.StatusInternalServerError || len(reported) != 1 {
			t.Fatalf("principal %v answered %d %s, reported %v", principal, response.Status, response.Body, reported)
		}

		told := string(response.Body) + reported[0].Error()
		if strings.Contains(told, "secret-value") || strings.Contains(string(response.Body), "userId") {
			t.Errorf("principal %v leaked: %s", principal, told)
		}
	}
}
