package seampact

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"runtime"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

type storedClaim struct {
	owner, fingerprint string
	reply              *StoredResponse
}

// memoryStore keeps claims as IdempotencyStore asks, and notes each call with the state of its context.
type memoryStore struct {
	mutex sync.Mutex
	kept  map[string]storedClaim
	calls []string
	// begun, completed and abandoned are given the request's context, and answer in the store's place when they fail.
	begun, completed, abandoned func(ctx context.Context) error
	last                        IdempotencyClaim
}

func (s *memoryStore) note(ctx context.Context, name string, answer func(ctx context.Context) error) error {
	s.calls = append(s.calls, name)

	if answer == nil {
		return ctx.Err()
	}

	return answer(ctx)
}

func (s *memoryStore) Begin(ctx context.Context, claim IdempotencyClaim) (IdempotencyBegin, error) {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	s.last = claim
	found, isKept := s.kept[claim.ID.Key]

	if !isKept {
		if s.kept == nil {
			s.kept = map[string]storedClaim{}
		}

		// Recorded even when the answer is lost.
		s.kept[claim.ID.Key] = storedClaim{owner: claim.ID.Owner, fingerprint: claim.Fingerprint}
	}

	if err := s.note(ctx, "begin", s.begun); err != nil {
		return IdempotencyBegin{}, err
	}

	switch {
	case !isKept:
		return IdempotencyBegin{State: IdempotencyStarted}, nil
	case found.fingerprint != claim.Fingerprint:
		return IdempotencyBegin{State: IdempotencyMismatch}, nil
	case found.reply == nil:
		return IdempotencyBegin{State: IdempotencyRunning}, nil
	default:
		return IdempotencyBegin{State: IdempotencyReplay, Reply: *found.reply}, nil
	}
}

func (s *memoryStore) Complete(ctx context.Context, claim ClaimID, reply StoredResponse) error {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	if err := s.note(ctx, "complete", s.completed); err != nil {
		return err
	}

	kept := s.kept[claim.Key]
	kept.reply = &reply
	s.kept[claim.Key] = kept

	return nil
}

func (s *memoryStore) Abandon(ctx context.Context, claim ClaimID) error {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	if err := s.note(ctx, "abandon", s.abandoned); err != nil {
		return err
	}

	if s.kept[claim.Key].owner == claim.Owner {
		delete(s.kept, claim.Key)
	}

	return nil
}

// newIdempotentBoundary serves a request that carries the key k1.
func newIdempotentBoundary(t *testing.T, body string) *boundary {
	t.Helper()

	served := newBoundary(t, body)
	inProgress := &ErrorContract{Code: "api.inProgress", Status: 409, Nature: "refused"}
	reused := &ErrorContract{Code: "api.keyReused", Status: 422, Nature: "refused"}

	served.operation.Idempotency = &IdempotencyContract{
		Path: "/tasks/{taskId}", KeyHeader: "idempotency-key", ReplayHeader: "Idempotency-Replayed", Lifetime: time.Hour,
	}
	served.operation.Request.Headers = append(served.operation.Request.Headers, Parameter{Name: "idempotency-key"})
	served.operation.Refusals = append(served.operation.Refusals,
		RefusalContract{Role: RefusalIdempotencyInProgress, Error: inProgress},
		RefusalContract{Role: RefusalIdempotencyKeyReused, Error: reused},
	)
	served.request.Header.Set("Idempotency-Key", "k1")

	return served
}

func claimed(store IdempotencyStore, handler func(x *Exchange) (StoredResponse, error)) func(x *Exchange) (StoredResponse, error) {
	return func(x *Exchange) (StoredResponse, error) {
		replay, isReplay, err := x.Claim(store, Caller{Identity: "user", Principal: map[string]any{"userId": "u1"}})
		if err != nil || isReplay {
			return replay, err
		}

		return handler(x)
	}
}

func answerOK(x *Exchange) (StoredResponse, error) {
	return x.Reply(Reply{Status: http.StatusOK, Body: map[string]any{"id": 7}})
}

func assertCalls(t *testing.T, store *memoryStore, want ...string) {
	t.Helper()

	if !slices.Equal(store.calls, want) {
		t.Errorf("got the store calls %v, want %v", store.calls, want)
	}
}

func TestClaim_ReplaysASuccess(t *testing.T) {
	store := &memoryStore{}

	first := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(store, answerOK))
	replayed := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(store, unreachedStep(t)))

	if first.Response.Status != 200 || first.Response.Header.Get("Idempotency-Replayed") != "" {
		t.Errorf("first: got %d %v", first.Response.Status, first.Response.Header)
	}

	want := first.Response.Header.Clone()
	want.Set("Idempotency-Replayed", "true")
	assertReply(t, replayed.Response, 200, want, `{"id":7}`)
	assertCalls(t, store, "begin", "complete", "begin")

	for _, each := range store.kept {
		if each.reply.Header.Get("Idempotency-Replayed") != "" {
			t.Error("the replay changes the reply the store keeps")
		}
	}

	if store.last.Operation != "updateTask" || store.last.Lifetime != time.Hour || strings.Contains(store.last.ID.Key, "k1") {
		t.Errorf("got the claim %+v", store.last)
	}
}

func TestClaim_RefusesAKeyInUse(t *testing.T) {
	store := &memoryStore{}

	outcome := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(store, func(x *Exchange) (StoredResponse, error) {
		running := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(store, unreachedStep(t)))
		if running.Response.Status != 409 {
			t.Errorf("while it runs: got %d, want 409", running.Response.Status)
		}

		return answerOK(x)
	}))
	if outcome.Response.Status != 200 {
		t.Fatalf("got %d", outcome.Response.Status)
	}

	reused := newIdempotentBoundary(t, `{"note":"other"}`).serve(claimed(store, unreachedStep(t)))
	if reused.Response.Status != 422 {
		t.Errorf("another body: got %d, want 422", reused.Response.Status)
	}

	assertCalls(t, store, "begin", "begin", "complete", "begin")
}

func TestClaim_RunsOneOfManyRequests(t *testing.T) {
	var (
		store = &memoryStore{}
		runs  atomic.Int64
		group sync.WaitGroup
	)

	for range 16 {
		served := newIdempotentBoundary(t, `{"note":"hi"}`)

		group.Go(func() {
			outcome := served.serve(claimed(store, func(x *Exchange) (StoredResponse, error) {
				runs.Add(1)

				return answerOK(x)
			}))
			if status := outcome.Response.Status; status != 200 && status != 409 {
				t.Errorf("got %d, want 200 or 409", status)
			}
		})
	}

	group.Wait()

	if runs.Load() != 1 {
		t.Errorf("the handler ran %d times, want once", runs.Load())
	}
}

func TestClaim_EndsWithTheReply(t *testing.T) {
	fail := func(err error) func(x *Exchange) (StoredResponse, error) {
		return func(*Exchange) (StoredResponse, error) { return StoredResponse{}, err }
	}

	tests := []struct {
		name      string
		sensitive bool
		handler   func(x *Exchange) (StoredResponse, error)
		status    int
		last      string
	}{
		{"an error of the handler", false, fail(&nilableError{code: "tasks.locked"}), 409, "complete"},
		{"an error no cache may keep", true, fail(&nilableError{code: "tasks.locked"}), 409, "abandon"},
		{"an error without its parameters", false, fail(&nilableError{code: "tasks.incomplete"}), 500, "abandon"},
		{"a reply without a status", false, func(*Exchange) (StoredResponse, error) { return StoredResponse{}, nil }, 500, "abandon"},
		{"a reply that ends nothing", false, func(*Exchange) (StoredResponse, error) { return StoredResponse{Status: 103}, nil }, 500, "abandon"},
		{"an unknown error", false, fail(errors.New("unknown")), 500, "abandon"},
		{"an input rule", false, func(x *Exchange) (StoredResponse, error) {
			issues := Issues{}
			issues.add(Issue{In: InBody, Rule: "app.closed"})

			return StoredResponse{}, x.Invalid(&issues)
		}, 400, "abandon"},
		{"a panic", false, func(*Exchange) (StoredResponse, error) { panic("broken") }, 500, "abandon"},
		{"an abort", false, func(*Exchange) (StoredResponse, error) { panic(http.ErrAbortHandler) }, 500, "abandon"},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			store := &memoryStore{}
			served := newIdempotentBoundary(t, `{"note":"hi"}`)
			served.operation.Errors[1].Sensitive = test.sensitive
			served.operation.Errors = append(served.operation.Errors,
				&ErrorContract{Code: "tasks.incomplete", Status: 409, Nature: "refused", RequiredParams: []string{"kind"}})

			if outcome := served.serve(claimed(store, test.handler)); outcome.Response.Status != test.status {
				t.Errorf("got %d, want %d", outcome.Response.Status, test.status)
			}

			assertCalls(t, store, "begin", test.last)

			if isKept := len(store.kept) == 1; isKept != (test.last == "complete") {
				t.Errorf("the key is kept: %t", isKept)
			}
		})
	}
}

func TestClaim_ReplaysAnErrorWithoutTheMark(t *testing.T) {
	store := &memoryStore{}
	locked := func(*Exchange) (StoredResponse, error) { return StoredResponse{}, &nilableError{code: "tasks.locked"} }

	first := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(store, locked))
	replayed := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(store, unreachedStep(t)))

	assertReply(t, replayed.Response, 409, first.Response.Header, string(first.Response.Body))
}

func TestClaim_OutlivesTheClient(t *testing.T) {
	for _, status := range []int{200, 500} {
		received, disconnect := context.WithCancel(t.Context())

		requireOpen := func(ctx context.Context) error {
			if _, hasDeadline := ctx.Deadline(); !hasDeadline {
				t.Error("a call of the store has no time limit")
			}

			return ctx.Err()
		}
		store := &memoryStore{completed: requireOpen, abandoned: requireOpen}
		store.begun = func(ctx context.Context) error {
			disconnect()

			return requireOpen(ctx)
		}

		served := newIdempotentBoundary(t, `{"note":"hi"}`)
		served.current = func() context.Context { return received }

		outcome := served.serve(claimed(store, func(x *Exchange) (StoredResponse, error) {
			if status == 200 {
				return answerOK(x)
			}

			return StoredResponse{}, x.Context().Err()
		}))

		if outcome.Response.Status != status || len(served.reports) != 0 {
			t.Errorf("got %d and the reports %v, want %d and none", outcome.Response.Status, served.reports, status)
		}

		if isKept := len(store.kept) == 1; isKept != (status == 200) {
			t.Errorf("a client gone before a %d: the key is kept: %t", status, isKept)
		}
	}
}

func TestClaim_ReleasesWhenTheGoroutineEnds(t *testing.T) {
	store := &memoryStore{}
	served := newIdempotentBoundary(t, `{"note":"hi"}`)

	var group sync.WaitGroup

	group.Go(func() {
		served.serve(claimed(store, func(*Exchange) (StoredResponse, error) {
			runtime.Goexit()

			return StoredResponse{}, nil
		}))
	})
	group.Wait()

	assertCalls(t, store, "begin", "abandon")
}

func TestClaim_AStoreThatFails(t *testing.T) {
	broken := errors.New("backend down")
	fail := func(context.Context) error { return broken }
	panics := func(context.Context) error { panic(broken) }
	declared := func(context.Context) error { return &nilableError{code: "tasks.locked"} }

	for _, begun := range []func(context.Context) error{fail, panics, declared} {
		store := &memoryStore{begun: begun}
		served := newIdempotentBoundary(t, `{"note":"hi"}`)

		served.assertInternalError(t, served.serve(claimed(store, unreachedStep(t))), 1)
		assertCalls(t, store, "begin", "abandon")

		if len(store.kept) != 0 {
			t.Error("the claim a failed Begin recorded is kept")
		}
	}

	for _, completed := range []func(context.Context) error{fail, panics} {
		store := &memoryStore{completed: completed}
		served := newIdempotentBoundary(t, `{"note":"hi"}`)

		if outcome := served.serve(claimed(store, answerOK)); outcome.Response.Status != 200 {
			t.Errorf("got %d, want the reply all the same", outcome.Response.Status)
		}

		assertCalls(t, store, "begin", "complete")

		if len(served.reports) != 1 || !errors.Is(served.reports[0].err, broken) {
			t.Errorf("got the reports %v, want the store's failure", served.reports)
		}
	}
}

// fixedStore answers Begin with what it holds.
type fixedStore struct {
	memoryStore

	begin IdempotencyBegin
}

func (s *fixedStore) Begin(context.Context, IdempotencyClaim) (IdempotencyBegin, error) {
	return s.begin, nil
}

func TestClaim_RefusesAStoresBadAnswer(t *testing.T) {
	for _, test := range []struct {
		begin IdempotencyBegin
		calls []string
	}{
		{IdempotencyBegin{}, []string{"abandon"}},
		{IdempotencyBegin{State: 9}, []string{"abandon"}},
		{IdempotencyBegin{State: IdempotencyReplay}, nil},
		{IdempotencyBegin{State: IdempotencyReplay, Reply: StoredResponse{Status: 500}}, nil},
	} {
		store := &fixedStore{begin: test.begin}
		served := newIdempotentBoundary(t, `{"note":"hi"}`)

		served.assertInternalError(t, served.serve(claimed(store, unreachedStep(t))), 1)
		assertCalls(t, &store.memoryStore, test.calls...)
	}

	bare := &fixedStore{begin: IdempotencyBegin{State: IdempotencyReplay, Reply: StoredResponse{Status: 204}}}
	outcome := newIdempotentBoundary(t, `{"note":"hi"}`).serve(claimed(bare, unreachedStep(t)))
	assertReply(t, outcome.Response, 204, http.Header{"Idempotency-Replayed": {"true"}}, "")
}

func TestClaim_ReportsAStoreThatFailsOnceTheClientIsGone(t *testing.T) {
	received, disconnect := context.WithCancel(t.Context())
	store := &memoryStore{begun: func(context.Context) error {
		disconnect()

		return fmt.Errorf("pool closed: %w", context.Canceled)
	}}
	served := newIdempotentBoundary(t, `{"note":"hi"}`)
	served.current = func() context.Context { return received }

	served.assertInternalError(t, served.serve(claimed(store, unreachedStep(t))), 1)
}

func TestClaim_KeepsItsReplyWhenTheLogPanics(t *testing.T) {
	loggedByAPanic(t)

	store := &memoryStore{completed: func(context.Context) error { return errDatabase }}
	served := newIdempotentBoundary(t, `{"note":"hi"}`)
	served.request.ReportUnexpected = nil

	if outcome := served.serve(claimed(store, answerOK)); outcome.Response.Status != 200 {
		t.Errorf("got %d, want the reply all the same", outcome.Response.Status)
	}
}

func TestClaim_WithoutAKeyCallsNoStore(t *testing.T) {
	store := &memoryStore{}
	served := newIdempotentBoundary(t, `{"note":"hi"}`)
	served.request.Header.Del("Idempotency-Key")

	if outcome := served.serve(claimed(store, answerOK)); outcome.Response.Status != 200 {
		t.Errorf("got %d", outcome.Response.Status)
	}

	assertCalls(t, store)
}

func TestClaim_RefusesABadContract(t *testing.T) {
	for _, spoil := range []func(operation *Operation){
		func(operation *Operation) { operation.Idempotency = nil },
		func(operation *Operation) { operation.Idempotency.KeyHeader = "x-other" },
	} {
		served := newIdempotentBoundary(t, `{"note":"hi"}`)
		spoil(served.operation)

		served.assertInternalError(t, served.serve(claimed(&memoryStore{}, unreachedStep(t))), 1)
	}
}

func TestClaim_KeepsTwoCallersApart(t *testing.T) {
	store := &memoryStore{}

	for _, caller := range []Caller{{}, {Identity: "user", Principal: "u1"}, {Identity: "user", Principal: "u2"}, {Identity: "admin", Principal: "u1"}} {
		outcome := newIdempotentBoundary(t, `{"note":"hi"}`).serve(func(x *Exchange) (StoredResponse, error) {
			if _, isReplay, err := x.Claim(store, caller); err != nil || isReplay {
				t.Errorf("%q: got a replay %t and %v", caller.Identity, isReplay, err)
			}

			return answerOK(x)
		})
		if outcome.Response.Status != 200 {
			t.Errorf("got %d", outcome.Response.Status)
		}
	}

	var anonymous *taskPayload

	for _, unusable := range []any{func() {}, nil, anonymous} {
		served := newIdempotentBoundary(t, `{"note":"hi"}`)

		served.assertInternalError(t, served.serve(func(x *Exchange) (StoredResponse, error) {
			_, _, err := x.Claim(store, Caller{Identity: "user", Principal: unusable})

			return StoredResponse{Status: 204}, err
		}), 1)
	}
}
