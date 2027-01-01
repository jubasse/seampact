package familytest_test

import (
	"bytes"
	"context"
	"errors"
	"net/http"
	"testing"
	"testing/synctest"
	"time"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

// questionKey holds the number of questions asked, in the context of a request.
type questionKey struct{}

// queryingHooks decides the effort of a task in the context of the request, as a hook that reads a database does.
type queryingHooks struct {
	contextHooks

	query func(ctx context.Context) error

	request  *http.Request
	contexts []context.Context
}

func (h *queryingHooks) DecideRightTasksSeeEffort(
	c *http.Request, _ calls.DecideRightTasksSeeEffortRequest,
) (seampact.Decision, error) {
	ctx := c.Context()
	h.request = c
	h.contexts = append(h.contexts, ctx)

	if h.query != nil {
		if err := h.query(ctx); err != nil {
			return seampact.Undecided, err
		}
	}

	*c = *c.WithContext(context.WithValue(ctx, questionKey{}, len(h.contexts)))

	if ctx.Err() != nil {
		return seampact.Undecided, ctx.Err()
	}

	return seampact.Allow, nil
}

// endedBy gives the request a context that the function returned ends.
func (h *queryingHooks) endedBy(t *testing.T) context.CancelFunc {
	t.Helper()

	client, leave := context.WithCancel(t.Context())

	h.replaced = func(context.Context) context.Context { return client }

	return leave
}

func createsTheTaskWithEffort() (calls.CreateTaskResult, error) {
	return calls.CreateTaskResponse201{Body: taskWithEffort(taskID), Location: shippedTaskPath}, nil
}

// TestAClientThatLeavesAfterTheHandlerWritesOnce: a question that ended with the client would release the key.
func TestAClientThatLeavesAfterTheHandlerWritesOnce(t *testing.T) {
	hooks, store := &queryingHooks{}, &claimStore{}
	leave := hooks.endedBy(t)
	handlers := &scriptedHandlers{createTask: func() (calls.CreateTaskResult, error) {
		leave()

		return createsTheTaskWithEffort()
	}}
	app := served{handlers: handlers, hooks: hooks, store: store}

	first, unexpected := app.reply(t, creation(), calls.ServeCreateTask)

	assertReports(t, unexpected, 0)
	assertStoreCalls(t, store, "begin", "complete")

	hooks.endedBy(t)

	retry, unexpected := app.reply(t, creation(), calls.ServeCreateTask)

	assertReports(t, unexpected, 0)
	assertHandled(t, handlers, 1)

	if first.Status != http.StatusCreated || !bytes.Equal(retry.Body, first.Body) {
		t.Errorf("the first answer is %d %s, and its retry %d %s", first.Status, first.Body, retry.Status, retry.Body)
	}
}

// TestEachQuestionOfAReplyHasItsOwnDeadline: the time of one question is not taken from the next, and what a hook leaves
// in the context reaches the next one. The framework then finds the context of the handler again.
func TestEachQuestionOfAReplyHasItsOwnDeadline(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		const slowQuery = 4 * time.Second

		hooks := &queryingHooks{query: func(context.Context) error {
			time.Sleep(slowQuery)

			return nil
		}}
		hooks.endedBy(t)

		app := served{
			handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID), taskWithEffort(otherTaskID)}},
			hooks:    hooks, store: &claimStore{},
		}

		reply, unexpected := app.reply(t, accessRequest{operation: "listTasks", path: tasksPath, headers: bearer()}, calls.ServeListTasks)

		assertReports(t, unexpected, 0)

		if reply.Status != http.StatusOK || len(hooks.contexts) != 2 {
			t.Fatalf("the answer is %d %s after %d questions, want 200 after 2", reply.Status, reply.Body, len(hooks.contexts))
		}

		if asked := hooks.contexts[1].Value(questionKey{}); asked != 1 {
			t.Errorf("the second question finds the value %v of the first, want 1", asked)
		}

		left := hooks.request.Context()
		if _, hasDeadline := left.Deadline(); hasDeadline || left.Err() != nil || left.Value(questionKey{}) != nil {
			t.Errorf("the framework finds the context of a question, %v, ended by %v", left, left.Err())
		}
	})
}

func TestAQuestionOfAReplyThatNeverEndsIsStopped(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		store := &claimStore{}
		hooks := &queryingHooks{query: func(ctx context.Context) error {
			select {
			case <-ctx.Done():
				return ctx.Err()
			case <-time.After(time.Hour):
				return nil
			}
		}}
		hooks.endedBy(t)

		app := served{handlers: &scriptedHandlers{createTask: createsTheTaskWithEffort}, hooks: hooks, store: store}

		reply, unexpected := app.reply(t, creation(), calls.ServeCreateTask)

		assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
		assertReports(t, unexpected, 1)
		assertStoreCalls(t, store, "begin", "abandon")

		if !errors.Is(errors.Join(unexpected...), context.DeadlineExceeded) {
			t.Errorf("the report is %v, want the deadline", unexpected)
		}
	})
}
