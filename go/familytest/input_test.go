package familytest_test

import (
	"net/http"
	"slices"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

// effortPointer is the member of a task only some callers may send.
const effortPointer = "/effort"

const draftPath = "/api/v1/me/drafts/" + taskID

func TestEveryIssueOfARequestIsInOneAnswer(t *testing.T) {
	hooks := &scriptedHooks{}
	sent := accessRequest{
		operation: "createTask", path: tasksPath, query: "page=2", headers: bearer(), body: `{"title":"","effort":"2"}`,
	}

	reply := servedAccess(t, sent, noRules(calls.CheckCreateTaskInput), hooks)

	assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
	assertIssues(t, reply.response, "/page", "/idempotency-key", "/title", "/effort")
}

func TestAWriteSendsTheVersionItReadBeforeItsOtherIssues(t *testing.T) {
	versions := map[string]struct {
		header string
		// key is the idempotency key, whose absence is an issue.
		key    string
		status int
		code   string
	}{
		"none, and no key": {status: http.StatusPreconditionRequired, code: "api.precondition_required"},
		"no tag, and no key": {
			header: "7", status: http.StatusPreconditionFailed, code: "api.precondition_failed",
		},
		"a tag, and no key": {header: `"7"`, status: http.StatusBadRequest, code: "api.schema_invalid"},
		"a tag":             {header: `"7"`, key: "key-1"},
		"a weak tag":        {header: `W/"7"`, key: "key-1"},
	}

	for name, each := range versions {
		t.Run(name, func(t *testing.T) {
			headers := bearer()

			if each.header != "" {
				headers["If-Match"] = each.header
			}

			if each.key != "" {
				headers["Idempotency-Key"] = each.key
			}

			sent := accessRequest{operation: "deleteDraft", path: draftPath, headers: headers}
			reply := servedAccess(t, sent, noRules(calls.CheckDeleteDraftInput), &scriptedHooks{})

			if each.status != 0 {
				assertStopped(t, reply, each.status, each.code)

				return
			}

			if got := assertLetIn(t, reply).Headers.IfMatch; got != "7" {
				t.Errorf("the handler gets the version %q, want 7", got)
			}
		})
	}
}

// The contract refuses a limit above the one of listChannels, and lowers one above that of listTasks.
func TestAListIsAskedWithTheLimitItServes(t *testing.T) {
	limits := map[string]int64{"": 50, "limit=20": 20, "limit=50": 50, "limit=51": 50}

	for query, want := range limits {
		t.Run("listTasks "+query, func(t *testing.T) {
			sent := accessRequest{operation: "listTasks", path: tasksPath, query: query, headers: bearer()}

			assertLimit(t, assertLetIn(t, servedAccess(t, sent, noRules(calls.CheckListTasksInput), &scriptedHooks{})).Query.Limit, want)
		})
	}

	t.Run("listChannels", func(t *testing.T) {
		sent := accessRequest{operation: "listChannels", path: "/api/v1/channels"}

		assertLimit(t, assertLetIn(t, servedAccess(t, sent, noRules(calls.CheckListChannelsInput), &scriptedHooks{})).Query.Limit, 100)
	})

	t.Run("listChannels above", func(t *testing.T) {
		sent := accessRequest{operation: "listChannels", path: "/api/v1/channels", query: "limit=101"}

		reply := servedAccess(t, sent, noRules(calls.CheckListChannelsInput), &scriptedHooks{})

		assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
	})
}

func assertLimit(t *testing.T, got *int64, want int64) {
	t.Helper()

	if got == nil {
		t.Fatalf("the handler gets no limit, want %d", want)
	}

	if *got != want {
		t.Errorf("the handler gets the limit %d, want %d", *got, want)
	}
}

// writeRequest is a request with the headers of a write.
func writeRequest(operation, path, body string) accessRequest {
	headers := bearer()
	headers["Idempotency-Key"] = "key-1"

	return accessRequest{operation: operation, path: path, headers: headers, body: body}
}

func TestTheRightOfARestrictedMemberIsAskedWhenItIsSent(t *testing.T) {
	let := []string{"identity", "channel", "throttle", "roles"}
	asked := append(slices.Clone(let), "roles for /effort")
	refused := denies[seampact.Decision](calls.APIForbiddenError{})

	requests := map[string]struct {
		body   string
		decide func() (seampact.Decision, error)
		asked  []string
		status int
		code   string
	}{
		"absent":              {body: `{"title":"Plain"}`, decide: refused, asked: let},
		"sent":                {body: `{"title":"Hard","effort":3}`, asked: asked},
		"sent as null":        {body: `{"title":"Plain","effort":null}`, asked: asked},
		"denied":              {`{"title":"Hard","effort":3}`, refused, asked, http.StatusForbidden, "api.forbidden"},
		"denied as null":      {`{"title":"Plain","effort":null}`, refused, asked, http.StatusForbidden, "api.forbidden"},
		"beside a bad member": {`{"title":"","effort":3}`, refused, let, http.StatusBadRequest, "api.schema_invalid"},
		"a hook that fails": {
			`{"title":"Hard","effort":3}`, denies[seampact.Decision](errStoreDown), asked, http.StatusInternalServerError, "api.internal",
		},
		"undecided": {
			`{"title":"Hard","effort":3}`, denies[seampact.Decision](nil), asked, http.StatusInternalServerError, "api.internal",
		},
	}

	for name, each := range requests {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{decideEffort: each.decide}
			reply := servedAccess(t, writeRequest("createTask", tasksPath, each.body), noRules(calls.CheckCreateTaskInput), hooks)

			assertAsked(t, hooks, each.asked...)

			if each.status == 0 {
				assertLetIn(t, reply)

				return
			}

			assertStopped(t, reply, each.status, each.code)

			// The caller is told which member they may not send, and nothing of a failure.
			isNamed := strings.Contains(string(reply.response.Body), `"pointer":"/effort"`)
			if isNamed != (each.status == http.StatusForbidden) {
				t.Errorf("the answer is %s", reply.response.Body)
			}
		})
	}
}

func TestTheRightOfARestrictedMemberIsAskedWithTheCheckedInput(t *testing.T) {
	purpose := seampact.Purpose{Pointer: effortPointer, Direction: seampact.FieldInput}

	t.Run("its parameters", func(t *testing.T) {
		hooks := &scriptedHooks{}

		assertLetIn(t, servedAccess(t, writeRequest("createTask", tasksPath, `{"title":"Hard","effort":3}`), noRules(calls.CheckCreateTaskInput), hooks))

		asked, _ := hooks.asked[len(hooks.asked)-1].(calls.DecideRightRolesRequest)

		if asked.Purpose != purpose || !slices.Equal(asked.Params.Allowed, []schemas.Role{schemas.RoleOwner}) {
			t.Errorf("the right is asked for %+v among %q", asked.Purpose, asked.Params.Allowed)
		}

		if asked.Operation != calls.OperationIDCreateTask || asked.Principal != *user() || asked.Channel.ID != channelID {
			t.Errorf("the right is asked with %v of %+v in %q", asked.Operation, asked.Principal, asked.Channel.ID)
		}
	})

	t.Run("its subject", func(t *testing.T) {
		hooks := &scriptedHooks{}
		sent := writeRequest("updateTask", tasksPath+"/"+taskID, `{"expectedVersion":1,"effort":3,"reauthToken":"token-2"}`)

		assertLetIn(t, servedAccess(t, sent, noRules(calls.CheckUpdateTaskInput), hooks))

		asked := askedWith[calls.DecideRightTasksSeeEffortRequest](t, hooks)

		if asked.Purpose != purpose || asked.SubjectID != taskID {
			t.Errorf("the right is asked for %+v on %v", asked.Purpose, asked.SubjectID)
		}
	})
}

func TestTheRightOfARestrictedMemberOfAMemberIsAskedWhenItIsSent(t *testing.T) {
	bodies := map[string]struct {
		body   string
		isSent bool
	}{
		"without the object":    {`{"title":"Plain"}`, false},
		"without it in the one": {`{"title":"Plain","planning":{}}`, false},
		"sent":                  {`{"title":"Hard","planning":{"effort":3}}`, true},
	}

	for name, each := range bodies {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{decideEffort: denies[seampact.Decision](calls.APIForbiddenError{})}
			reply := servedAccess(t, writeRequest("createTask", tasksPath, each.body), noRules(calls.CheckCreateTaskInput), hooks)

			if !each.isSent {
				assertLetIn(t, reply)
				assertAsked(t, hooks, "identity", "channel", "throttle", "roles")

				return
			}

			assertStopped(t, reply, http.StatusForbidden, "api.forbidden")
			assertAsked(t, hooks, "identity", "channel", "throttle", "roles", "roles for /planning/effort")

			if !strings.Contains(string(reply.response.Body), `"pointer":"/planning/effort"`) {
				t.Errorf("the answer is %s", reply.response.Body)
			}
		})
	}

	t.Run("sent in an item of a list", func(t *testing.T) {
		hooks := &scriptedHooks{decideEffort: denies[seampact.Decision](calls.APIForbiddenError{})}
		sent := writeRequest("importTasks", tasksPath+"/import", `[{"title":"First"},{"title":"Second","planning":{"effort":3}}]`)

		assertStopped(t, servedAccess(t, sent, noRules(calls.CheckImportTasksInput), hooks), http.StatusForbidden, "api.forbidden")
		assertAsked(t, hooks, "identity", "channel", "throttle", "roles", "roles for /planning/effort")
	})
}

func TestTheRightOfARestrictedMemberIsAskedOnceForAListOfBodies(t *testing.T) {
	bodies := map[string]struct {
		body   string
		isSent bool
	}{
		"in no item":            {`[{"title":"First"},{"title":"Second"}]`, false},
		"without an item":       {`[]`, false},
		"in the second item":    {`[{"title":"First"},{"title":"Second","effort":3}]`, true},
		"as null in the second": {`[{"title":"First"},{"title":"Second","effort":null}]`, true},
		"in two items":          {`[{"title":"First","effort":2},{"title":"Second","effort":3}]`, true},
	}

	for name, each := range bodies {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{decideEffort: denies[seampact.Decision](calls.APIForbiddenError{})}
			reply := servedAccess(t, writeRequest("importTasks", tasksPath+"/import", each.body), noRules(calls.CheckImportTasksInput), hooks)

			if !each.isSent {
				assertLetIn(t, reply)
				assertAsked(t, hooks, "identity", "channel", "throttle", "roles")

				return
			}

			assertStopped(t, reply, http.StatusForbidden, "api.forbidden")
			assertAsked(t, hooks, "identity", "channel", "throttle", "roles", "roles for /effort")
		})
	}
}
