package familytest_test

import (
	"context"
	"errors"
	"maps"
	"net/http"
	"slices"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

const (
	shipTask    = `{"title":"Ship"}`
	discardPath = "/api/v1/drafts/" + taskID
)

type keptClaim struct {
	owner, fingerprint string
	reply              *seampact.StoredResponse
}

// claimStore keeps the claims of the requests of one test, sent one after the other, and notes its calls.
type claimStore struct {
	kept  map[string]keptClaim
	calls []string
}

func (s *claimStore) Begin(_ context.Context, claim seampact.IdempotencyClaim) (seampact.IdempotencyBegin, error) {
	s.calls = append(s.calls, "begin")

	kept, isKept := s.kept[claim.ID.Key]

	switch {
	case !isKept:
		if s.kept == nil {
			s.kept = map[string]keptClaim{}
		}

		s.kept[claim.ID.Key] = keptClaim{owner: claim.ID.Owner, fingerprint: claim.Fingerprint}

		return seampact.IdempotencyBegin{State: seampact.IdempotencyStarted}, nil
	case kept.fingerprint != claim.Fingerprint:
		return seampact.IdempotencyBegin{State: seampact.IdempotencyMismatch}, nil
	case kept.reply == nil:
		return seampact.IdempotencyBegin{State: seampact.IdempotencyRunning}, nil
	default:
		return seampact.IdempotencyBegin{State: seampact.IdempotencyReplay, Reply: *kept.reply}, nil
	}
}

func (s *claimStore) Complete(_ context.Context, claim seampact.ClaimID, reply seampact.StoredResponse) error {
	s.calls = append(s.calls, "complete")

	kept := s.kept[claim.Key]
	kept.reply = &reply
	s.kept[claim.Key] = kept

	return nil
}

func (s *claimStore) Abandon(_ context.Context, claim seampact.ClaimID) error {
	s.calls = append(s.calls, "abandon")

	if s.kept[claim.Key].owner == claim.Owner {
		delete(s.kept, claim.Key)
	}

	return nil
}

func assertStoreCalls(t *testing.T, store *claimStore, want ...string) {
	t.Helper()

	if !slices.Equal(store.calls, want) {
		t.Errorf("the store's calls are %q, want %q", store.calls, want)
	}
}

// servedClaim is the answer to a request whose key goes to store.
func servedClaim[Input any](
	t *testing.T, sent accessRequest, check ruledSteps[Input], hooks calls.Hooks, store *claimStore, rules calls.InputRules,
) accessReply[Input] {
	t.Helper()

	return servedSteps(t, sent, func(c *http.Request, x *seampact.Exchange) (Input, *seampact.StoredResponse, error) {
		return check(c, x, hooks, store, rules)
	})
}

// createdTask is the answer to a createTask with a key, asked with the app's rules.
func createdTask(
	t *testing.T, body string, store *claimStore, rules calls.CreateTaskInputRules,
) accessReply[calls.CreateTaskInput] {
	t.Helper()

	sent := writeRequest("createTask", tasksPath, body)

	return servedClaim(t, sent, calls.CheckCreateTaskInput, &scriptedHooks{}, store, calls.InputRules{CreateTask: rules})
}

func assertReplayed[Input any](t *testing.T, reply accessReply[Input]) {
	t.Helper()

	if reply.input != nil {
		t.Errorf("the handler runs again with %+v", *reply.input)
	}

	mark := reply.response.Header.Get("Idempotency-Replayed")
	if reply.response.Status != http.StatusNoContent || mark != "true" {
		t.Errorf("the answer is %d %s, marked %q: %v", reply.response.Status, reply.response.Body, mark, reply.unexpected)
	}
}

func TestARetryGetsTheReplyOfItsFirstRequest(t *testing.T) {
	store := &claimStore{}

	first := createdTask(t, shipTask, store, calls.CreateTaskInputRules{})

	assertLetIn(t, first)
	assertStoreCalls(t, store, "begin", "complete")

	if mark, isMarked := first.response.Header["Idempotency-Replayed"]; isMarked {
		t.Errorf("the first answer is marked as replayed: %q", mark)
	}

	retry := createdTask(t, shipTask, store, calls.CreateTaskInputRules{
		Path: neverAsked[calls.CreateTaskPath](t), Headers: neverAsked[calls.CreateTaskHeaders](t), Body: neverAsked[schemas.CreateTask](t),
	})

	assertReplayed(t, retry)
	assertStoreCalls(t, store, "begin", "complete", "begin")
}

func TestAKeyInUseIsRefused(t *testing.T) {
	t.Run("for another body", func(t *testing.T) {
		store := &claimStore{}

		assertLetIn(t, createdTask(t, shipTask, store, calls.CreateTaskInputRules{}))

		reused := createdTask(t, `{"title":"Sink"}`, store, calls.CreateTaskInputRules{})

		assertStopped(t, reused, http.StatusUnprocessableEntity, "api.idempotency_key_reused")
	})

	t.Run("while its first request runs", func(t *testing.T) {
		store := &claimStore{}
		retry := func(*schemas.CreateTask) {
			second := createdTask(t, shipTask, store, calls.CreateTaskInputRules{})

			assertStopped(t, second, http.StatusConflict, "api.idempotency_in_progress")
		}

		// A rule runs between the claim and the reply.
		asked := 0
		first := createdTask(t, shipTask, store, calls.CreateTaskInputRules{Body: changes(&asked, retry)})

		assertLetIn(t, first)
		assertRulesAsked(t, asked, 1)
		assertStoreCalls(t, store, "begin", "begin", "complete")
	})
}

func TestARuleThatStopsARequestReleasesItsKey(t *testing.T) {
	t.Run("a refusal", func(t *testing.T) {
		store := &claimStore{}
		rules := calls.CreateTaskInputRules{Body: refuses[schemas.CreateTask]("taken", "/title")}

		refused := createdTask(t, `{"title":"Taken"}`, store, rules)

		assertStopped(t, refused, http.StatusBadRequest, "api.schema_invalid")
		assertStoreCalls(t, store, "begin", "abandon")

		assertLetIn(t, createdTask(t, shipTask, store, calls.CreateTaskInputRules{}))
	})

	t.Run("a failure", func(t *testing.T) {
		store := &claimStore{}

		failed := createdTask(t, shipTask, store, calls.CreateTaskInputRules{Body: fails[schemas.CreateTask]})

		assertStopped(t, failed, http.StatusInternalServerError, "api.internal")
		assertStoreCalls(t, store, "begin", "abandon")

		if !errors.Is(errors.Join(failed.unexpected...), errStoreDown) {
			t.Errorf("the app gets the reports %v, want its own error", failed.unexpected)
		}

		assertLetIn(t, createdTask(t, shipTask, store, calls.CreateTaskInputRules{}))
	})
}

func TestARefusedRequestTakesNoKey(t *testing.T) {
	t.Run("a wrong body", func(t *testing.T) {
		store := &claimStore{}

		assertStopped(t, createdTask(t, `{"title":""}`, store, calls.CreateTaskInputRules{}), http.StatusBadRequest, "api.schema_invalid")
		assertStoreCalls(t, store)
	})

	t.Run("a member the caller may not send", func(t *testing.T) {
		store := &claimStore{}
		hooks := &scriptedHooks{decideEffort: denies[seampact.Decision](calls.APIForbiddenError{})}
		sent := writeRequest("createTask", tasksPath, `{"title":"Hard","effort":3}`)

		reply := servedClaim(t, sent, calls.CheckCreateTaskInput, hooks, store, calls.InputRules{})

		assertStopped(t, reply, http.StatusForbidden, "api.forbidden")
		assertStoreCalls(t, store)
	})

	t.Run("a value that is not the caller's", func(t *testing.T) {
		store := &claimStore{}
		sent := writeRequest("assignTask", tasksPath+"/"+taskID+"/assign", `{"userId":"`+otherUserID+`"}`)

		reply := servedClaim(t, sent, calls.CheckAssignTaskInput, &scriptedHooks{}, store, calls.InputRules{})

		assertBound(t, reply, false)
		assertStoreCalls(t, store)
	})
}

// draftRequest writes on a draft with the key, as a guest without headers.
func draftRequest(operation, path string, headers map[string]string) accessRequest {
	sent := map[string]string{"Idempotency-Key": "key-1", "If-Match": `"7"`}
	maps.Copy(sent, headers)

	return accessRequest{operation: operation, path: path, headers: sent}
}

// assertClaimedFor tells whether the key a request took is that of caller: a claim of caller finds its reply.
func assertClaimedFor(t *testing.T, sent accessRequest, store *claimStore, caller seampact.Caller) {
	t.Helper()

	reply := servedSteps(t, sent, func(_ *http.Request, x *seampact.Exchange) (struct{}, *seampact.StoredResponse, error) {
		replay, isReplay, err := x.Claim(store, caller)
		if err != nil || !isReplay {
			return struct{}{}, nil, err
		}

		return struct{}{}, &replay, nil
	})

	assertReplayed(t, reply)
}

func TestAKeyIsThatOfItsCaller(t *testing.T) {
	signedIn := seampact.Caller{Identity: "user", Principal: user()}

	t.Run("a caller the operation requires", func(t *testing.T) {
		store := &claimStore{}

		assertLetIn(t, createdTask(t, shipTask, store, calls.CreateTaskInputRules{}))
		assertClaimedFor(t, writeRequest("createTask", tasksPath, shipTask), store, signedIn)
	})

	t.Run("a caller beside guests", func(t *testing.T) {
		store := &claimStore{}
		sent := draftRequest("deleteDraft", draftPath, bearer())

		assertLetIn(t, servedClaim(t, sent, calls.CheckDeleteDraftInput, &scriptedHooks{}, store, calls.InputRules{}))
		assertClaimedFor(t, sent, store, signedIn)
	})

	t.Run("a guest", func(t *testing.T) {
		store := &claimStore{}
		sent := draftRequest("deleteDraft", draftPath, nil)

		assertLetIn(t, servedClaim(t, sent, calls.CheckDeleteDraftInput, &scriptedHooks{}, store, calls.InputRules{}))
		assertClaimedFor(t, sent, store, seampact.Caller{})
	})

	t.Run("anyone", func(t *testing.T) {
		store := &claimStore{}
		sent := draftRequest("discardDraft", discardPath, nil)

		assertLetIn(t, servedClaim(t, sent, calls.CheckDiscardDraftInput, &scriptedHooks{}, store, calls.InputRules{}))
		assertClaimedFor(t, sent, store, seampact.Caller{})
	})
}

func TestTwoCallersWithOneKeyDoNotMeet(t *testing.T) {
	t.Run("two users", func(t *testing.T) {
		store := &claimStore{}
		sent := writeRequest("createTask", tasksPath, shipTask)
		other := &scriptedHooks{authenticateUser: func() (*schemas.UserPrincipal, error) {
			return &schemas.UserPrincipal{UserID: otherUserID}, nil
		}}

		assertLetIn(t, servedClaim(t, sent, calls.CheckCreateTaskInput, &scriptedHooks{}, store, calls.InputRules{}))
		assertLetIn(t, servedClaim(t, sent, calls.CheckCreateTaskInput, other, store, calls.InputRules{}))
		assertStoreCalls(t, store, "begin", "complete", "begin", "complete")
	})

	t.Run("a guest and a user", func(t *testing.T) {
		store := &claimStore{}

		for _, headers := range []map[string]string{nil, bearer()} {
			sent := draftRequest("deleteDraft", draftPath, headers)

			assertLetIn(t, servedClaim(t, sent, calls.CheckDeleteDraftInput, &scriptedHooks{}, store, calls.InputRules{}))
		}

		assertStoreCalls(t, store, "begin", "complete", "begin", "complete")
	})
}

func TestARequestWithoutAKeyCallsNoStore(t *testing.T) {
	t.Run("where the contract requires one", func(t *testing.T) {
		store := &claimStore{}
		sent := accessRequest{operation: "createTask", path: tasksPath, headers: bearer(), body: shipTask}

		reply := servedClaim(t, sent, calls.CheckCreateTaskInput, &scriptedHooks{}, store, calls.InputRules{})

		assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
		assertIssues(t, reply.response, "/idempotency-key")
		assertStoreCalls(t, store)
	})

	t.Run("where it does not", func(t *testing.T) {
		store := &claimStore{}
		sent := accessRequest{operation: "discardDraft", path: discardPath}

		for range 2 {
			assertLetIn(t, servedClaim(t, sent, calls.CheckDiscardDraftInput, &scriptedHooks{}, store, calls.InputRules{}))
		}

		assertStoreCalls(t, store)
	})
}
