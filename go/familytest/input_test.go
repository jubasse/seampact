package familytest_test

import (
	"net/http"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
)

func TestEveryIssueOfARequestIsInOneAnswer(t *testing.T) {
	hooks := &scriptedHooks{}
	sent := accessRequest{
		operation: "createTask", path: tasksPath, query: "page=2", headers: bearer(), body: `{"title":"","effort":"2"}`,
	}

	reply := servedAccess(t, sent, calls.CheckCreateTaskInput, hooks)

	assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
	assertIssues(t, reply.response, "/page", "/idempotency-key", "/title", "/effort")
}

func TestAWriteSendsTheVersionItReadBeforeItsOtherIssues(t *testing.T) {
	const draftPath = "/api/v1/me/drafts/" + taskID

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
			reply := servedAccess(t, sent, calls.CheckDeleteDraftInput, &scriptedHooks{})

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

			assertLimit(t, assertLetIn(t, servedAccess(t, sent, calls.CheckListTasksInput, &scriptedHooks{})).Query.Limit, want)
		})
	}

	t.Run("listChannels", func(t *testing.T) {
		sent := accessRequest{operation: "listChannels", path: "/api/v1/channels"}

		assertLimit(t, assertLetIn(t, servedAccess(t, sent, calls.CheckListChannelsInput, &scriptedHooks{})).Query.Limit, 100)
	})

	t.Run("listChannels above", func(t *testing.T) {
		sent := accessRequest{operation: "listChannels", path: "/api/v1/channels", query: "limit=101"}

		reply := servedAccess(t, sent, calls.CheckListChannelsInput, &scriptedHooks{})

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
