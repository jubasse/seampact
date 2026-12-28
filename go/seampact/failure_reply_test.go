package seampact

import (
	"errors"
	"fmt"
	"net/http"
	"strings"
	"testing"
)

var errDatabase = errors.New("the database password is hunter2")

type lockedParams struct {
	LockedBy any `json:"lockedBy"`
}

type lockedError struct {
	api, code string
	params    any
}

func (e lockedError) Error() string { return e.code }

func (e lockedError) ContractError() ErrorDetail {
	return ErrorDetail{API: e.api, Code: e.code, Params: e.params, RetryAfterMs: 1200}
}

func tasksAPI() (*API, *Operation) {
	invalid := &ErrorContract{Code: "api.invalid", Status: 400, Nature: "refused"}
	tooLarge := &ErrorContract{Code: "api.tooLarge", Status: 413, Nature: "refused"}
	taskNotFound := &ErrorContract{Code: "tasks.notFound", Status: 404, Nature: "refused"}

	update := &Operation{
		ID:          "updateTask",
		Method:      http.MethodPatch,
		ErrorFormat: problemFormat,
		Errors:      []*ErrorContract{taskNotFound, {Code: "tasks.locked", Status: 409, Nature: "refused"}},
		Refusals: []RefusalContract{
			{Role: RefusalForbidden, Error: taskNotFound},
			{Role: RefusalSchemaInvalid, Error: invalid, Params: TemplateObject{Members: []TemplateMember{slotMember("issues")}}},
			{Role: RefusalPayloadTooLarge, Error: tooLarge, Params: TemplateObject{Members: []TemplateMember{
				{Name: TemplateText("limit"), Value: TemplateSlot{Slot: "limitBytes"}},
			}}},
		},
		Responses: []ResponseContract{{Status: 200, Media: "application/json"}, {Status: 204}},
	}

	return &API{
		ID:            "tasks",
		BasePaths:     []string{"/v1"},
		ErrorFormat:   envelopeFormat,
		InternalError: &ErrorContract{Code: "api.internal", Status: 500, Nature: "failed", Title: "Internal error"},
		NotFound:      &ErrorContract{Code: "api.notFound", Status: 404, Nature: "refused"},
		Operations:    []*Operation{update},
	}, update
}

var problemHeader = http.Header{"Content-Type": {"application/problem+json"}}

func TestAPI_FailureOfTheContract(t *testing.T) {
	api, update := tasksAPI()
	locked := lockedError{api: "tasks", code: "tasks.locked", params: lockedParams{LockedBy: "u_1"}}
	lockedHeader := http.Header{"Content-Type": {"application/problem+json"}, "Retry-After": {"2"}}
	lockedBody := `{"status":409,"code":"tasks.locked","nature":"refused","lockedBy":"u_1"}`

	var issues Issues

	issues.add(issue{In: InHeader, Pointer: "/x-trace", Rule: "minLength"})
	issues.add(issue{In: InQuery, Pointer: "/sort/0", Rule: "enum"})

	for _, test := range []struct {
		name   string
		err    error
		status int
		header http.Header
		body   string
	}{
		{"a declared code", locked, 409, lockedHeader, lockedBody},
		{"a pointer to it, inside another", errors.Join(errDatabase, &locked), 409, lockedHeader, lockedBody},
		{"a code without parameters", lockedError{api: "tasks", code: "tasks.notFound"}, 404, lockedHeader, `{"status":404,"code":"tasks.notFound","nature":"refused"}`},
		{"a refusal without parameters", &refusedError{role: RefusalForbidden}, 404, problemHeader, `{"status":404,"code":"tasks.notFound","nature":"refused"}`},
		{"a body too large", payloadTooLargeError{limitBytes: 1 << 40}, 413, problemHeader, `{"status":413,"code":"api.tooLarge","nature":"refused","limit":1099511627776}`},
		{
			"issues", issues.refusal(), 400, problemHeader,
			`{"status":400,"code":"api.invalid","nature":"refused","issues":[{"in":"header","pointer":"/x-trace","rule":"minLength"},{"in":"query","pointer":"/sort/0","rule":"enum"}]}`,
		},
		{
			"a malformed body", &malformedError{issue: issue{In: InBody, Rule: ruleType}, cause: errNotStrictJSON}, 400, problemHeader,
			`{"status":400,"code":"api.invalid","nature":"refused","issues":[{"in":"body","pointer":"","rule":"type"}]}`,
		},
		{"an unknown route", errUnknownRoute, 404, http.Header{"Content-Type": {"application/json"}}, `{"error":{"code":"api.notFound","title":null,"params":null}}`},
	} {
		t.Run(test.name, func(t *testing.T) {
			failure := api.failure(update, test.err)
			if failure.unexpected != nil {
				t.Errorf("got the unexpected error %v", failure.unexpected)
			}

			assertReply(t, failure.reply, test.status, test.header, test.body)
		})
	}
}

func TestAPI_FailureTheContractDoesNotDeclare(t *testing.T) {
	api, update := tasksAPI()

	for _, test := range []struct {
		name string
		err  error
		want string
	}{
		{"an unknown error", errDatabase, "the database password is hunter2"},
		{"a code of another operation", lockedError{api: "tasks", code: "tasks.closed"}, `does not declare the code "tasks.closed"`},
		{"the code of another api", lockedError{api: "billing", code: "tasks.locked"}, `of api "billing"`},
		{"parameters that are not JSON", lockedError{api: "tasks", code: "tasks.locked", params: lockedParams{LockedBy: func() {}}}, `the parameters of the code "tasks.locked"`},
		{"a role without a code", errUnsupportedMedia, `operation "updateTask" declares no unsupportedMediaType code`},
		{"another one", &refusedError{role: RefusalCSRFInvalid}, `declares no csrfInvalid code`},
	} {
		t.Run(test.name, func(t *testing.T) {
			failure := api.failure(update, test.err)
			if failure.unexpected == nil || !strings.Contains(failure.unexpected.Error(), test.want) {
				t.Errorf("got the unexpected error %v, want %q", failure.unexpected, test.want)
			}

			assertReply(t, failure.reply, 500, problemHeader,
				`{"title":"Internal error","status":500,"code":"api.internal","nature":"failed"}`)
		})
	}

	update.Errors[1].RequiredParams = []string{"kind"}

	var noParams *lockedParams

	for name, params := range map[string]any{"none": nil, "a nil pointer": noParams, "an empty object": map[string]any{}, "no object": 3} {
		failure := api.failure(update, lockedError{api: "tasks", code: "tasks.locked", params: params})
		if failure.reply.Status != 500 || failure.unexpected == nil || !strings.Contains(failure.unexpected.Error(), `without its required parameter "kind"`) {
			t.Errorf("parameters that are %s: got %d and %v", name, failure.reply.Status, failure.unexpected)
		}
	}

	if failure := api.failure(update, fmt.Errorf("save: %w", errDatabase)); !errors.Is(failure.unexpected, errDatabase) {
		t.Errorf("got %v, want the app's own error inside", failure.unexpected)
	}
}

func TestAPI_RenderNotFound_IsBareWithoutACode(t *testing.T) {
	api, _ := tasksAPI()
	api.NotFound = nil

	assertReply(t, api.RenderNotFound(), 404, http.Header{}, "")
}

func TestOperation_Response(t *testing.T) {
	_, update := tasksAPI()

	reply, err := update.response(Reply{Status: 200, Body: taskPayload{ID: 7}}, Request{})
	if err != nil {
		t.Fatal(err)
	}

	assertReply(t, reply, 200, http.Header{"Content-Type": {"application/json"}}, `{"id":7}`)

	for _, status := range []int{0, 201, 304} {
		_, err := update.response(Reply{Status: status}, Request{})
		if err == nil || !strings.Contains(err.Error(), fmt.Sprintf("status %d,", status)) {
			t.Errorf("status %d: got the error %v, want one that names it", status, err)
		}
	}
}

func TestRefusedError_PrintsNoSlot(t *testing.T) {
	refused := &refusedError{role: RefusalSchemaInvalid, slots: []member{{name: "issues", value: textValue("hunter2")}}}

	for _, printed := range []string{fmt.Sprintf("%+v", refused), fmt.Sprintf("%#v", refused), refused.Error()} {
		if strings.Contains(printed, "hunter2") {
			t.Errorf("got %s", printed)
		}
	}
}
