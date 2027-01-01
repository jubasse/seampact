package familytest_test

import (
	"bytes"
	"context"
	"maps"
	"net/http"
	"slices"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

const (
	revisePath = tasksPath + "/" + taskID + "/revise"
	readPath   = tasksPath + "/" + taskID + "/read"
	reviseTask = `{"expectedVersion":7,"title":"Ship"}`
)

// versionedHandlers answers the task at one version, or the error a test sets.
type versionedHandlers struct {
	app

	version int64
	err     error
	revised *int
}

func (h versionedHandlers) task() schemas.Task {
	task := shippedTask()
	task.Version = h.version

	return task
}

func (h versionedHandlers) ReviseTask(context.Context, calls.ReviseTaskInput) (calls.ReviseTaskResult, error) {
	if h.revised != nil {
		*h.revised++
	}

	if h.err != nil {
		return nil, h.err
	}

	return calls.ReviseTaskResponse200{Body: h.task()}, nil
}

func (h versionedHandlers) ReadTask(context.Context, calls.ReadTaskInput) (calls.ReadTaskResult, error) {
	return calls.ReadTaskResponse200{Body: h.task()}, h.err
}

func servedBy(handlers calls.Handlers) served {
	return served{handlers: handlers, hooks: &scriptedHooks{}, store: &claimStore{}}
}

func revision() accessRequest {
	sent := writeRequest("reviseTask", revisePath, reviseTask)
	sent.headers["If-Match"] = `"7"`

	return sent
}

func reading() accessRequest {
	return accessRequest{operation: "readTask", path: readPath, headers: bearer()}
}

// deprecatedHeaders are those of a deprecated success, beside the tag of its version.
func deprecatedHeaders(tag string) map[string]string {
	return map[string]string{
		"ETag":        tag,
		"Deprecation": "@1798675200",
		"Sunset":      "Wed, 30 Jun 2027 00:00:00 GMT",
		"Link":        "<" + tasksPath + "/" + taskID + `>; rel="successor-version"`,
	}
}

// assertDerivedHeaders compares every line of the four headers; one that is not wanted must be absent.
func assertDerivedHeaders(t *testing.T, reply seampact.StoredResponse, want map[string]string) {
	t.Helper()

	for name := range maps.Keys(deprecatedHeaders("")) {
		var lines []string
		if value, isWanted := want[name]; isWanted {
			lines = []string{value}
		}

		if got := reply.Header.Values(name); !slices.Equal(got, lines) {
			t.Errorf("the lines of %s are %q, want %q", name, got, lines)
		}
	}
}

func TestAVersionedAndDeprecatedSuccessCarriesItsHeadersWhenReplayedToo(t *testing.T) {
	revised := 0
	app := servedBy(versionedHandlers{version: 7, revised: &revised})

	first, _ := app.reply(t, revision(), calls.ServeReviseTask)
	replay, unexpected := app.reply(t, revision(), calls.ServeReviseTask)

	assertReports(t, unexpected, 0)

	for _, reply := range []seampact.StoredResponse{first, replay} {
		if reply.Status != http.StatusOK {
			t.Fatalf("the answer is %d %s, want 200", reply.Status, reply.Body)
		}

		assertDerivedHeaders(t, reply, deprecatedHeaders(`"7"`))
	}

	if revised != 1 || !bytes.Equal(first.Body, replay.Body) {
		t.Errorf("the handler ran %d times, and the replay is %s, want %s", revised, replay.Body, first.Body)
	}
}

func TestAVersionThatIsNoEntityTagIsUnexpectedAndHasNoDerivedHeader(t *testing.T) {
	app := servedBy(versionedHandlers{version: 1 << 53})

	revised, unexpectedRevision := app.reply(t, revision(), calls.ServeReviseTask)
	read, unexpectedRead := app.reply(t, reading(), calls.ServeReadTask)

	assertReports(t, unexpectedRevision, 1)
	assertReports(t, unexpectedRead, 1)

	for _, reply := range []seampact.StoredResponse{revised, read} {
		assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
		assertDerivedHeaders(t, reply, nil)
	}
}

func TestAnErrorOfADeprecatedOperationHasNoDerivedHeader(t *testing.T) {
	withoutVersion := revision()
	delete(withoutVersion.headers, "If-Match")

	refused, _ := servedBy(versionedHandlers{version: 7}).reply(t, withoutVersion, calls.ServeReviseTask)
	answered, _ := servedBy(versionedHandlers{err: calls.APINotFoundError{}}).reply(t, reading(), calls.ServeReadTask)

	assertReplyCode(t, refused, http.StatusPreconditionRequired, "api.precondition_required")
	assertReplyCode(t, answered, http.StatusNotFound, "api.not_found")
	assertDerivedHeaders(t, refused, nil)
	assertDerivedHeaders(t, answered, nil)
}

// The cache of readTask asks for a tag of the body: the one of the version is sent in its place, once.
func TestACachedReadIsTaggedWithItsVersion(t *testing.T) {
	app := servedBy(versionedHandlers{version: 7})

	read, unexpected := app.reply(t, reading(), calls.ServeReadTask)

	assertReports(t, unexpected, 0)
	assertDerivedHeaders(t, read, deprecatedHeaders(`"7"`))

	held := reading()
	held.headers["If-None-Match"] = `"7"`

	known, unexpected := app.reply(t, held, calls.ServeReadTask)

	assertReports(t, unexpected, 0)
	assertDerivedHeaders(t, known, map[string]string{"ETag": `"7"`})

	if known.Status != http.StatusNotModified || len(known.Body) != 0 {
		t.Errorf("the answer is %d %s, want 304 without a body", known.Status, known.Body)
	}
}
