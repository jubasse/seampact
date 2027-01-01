package familytest_test

// The pages of the package guardedpages, whose items hold the members x/y and, in each step, a~b: who sees what in them.

import (
	"bytes"
	"context"
	"errors"
	"net/http"
	"slices"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/guardedpages"
	"github.com/jubasse/seampact/go/familytest/generated/guardedpages/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

const (
	stepID      = "40000000-0000-4000-8000-000000000001"
	otherStepID = "40000000-0000-4000-8000-000000000002"

	guardedTotal = 41
	guardedLink  = `<?limit=2&cursor=c%202>; rel="next"`
)

// guardedTasks are two tasks, each with every guarded member.
func guardedTasks() []schemas.Task {
	task := func(id, step string) schemas.Task {
		shipped := shippedTask()

		return schemas.Task{
			TaskID: id, Title: shipped.Title, State: schemas.TaskStateOpen, Version: shipped.Version, CreatedAt: shipped.CreatedAt,
			XY: new(int64(5)), Steps: []schemas.Step{{StepID: step, AB: new(int64(6))}},
		}
	}

	return []schemas.Task{task(taskID, stepID), task(otherTaskID, otherStepID)}
}

// guardedTaskJSON is a task of guardedTasks, with the guarded members a caller sees.
func guardedTaskJSON(id, step string, seesTask, seesStep bool) string {
	ownMember, memberOfStep := "", ""

	if seesTask {
		ownMember = `"x/y":5,`
	}

	if seesStep {
		memberOfStep = `,"a~b":6`
	}

	return strings.TrimSuffix(taskJSON(id, ""), "}") + "," + ownMember + `"steps":[{"stepId":"` + step + `"` + memberOfStep + `}]}`
}

func guardedPageJSON(tasks ...string) string {
	return `{"items":[` + strings.Join(tasks, ",") + `],"total":41}`
}

// guardedPages answers every list of the package guardedpages with a page of its tasks.
type guardedPages struct {
	tasks []schemas.Task
	// answering runs in the handler, where it is set.
	answering func()
	handled   int
}

func (h *guardedPages) answer() *string {
	h.handled++

	if h.answering != nil {
		h.answering()
	}

	return new("c 2")
}

func (h *guardedPages) ListTasks(context.Context, guardedpages.ListTasksInput) (guardedpages.ListTasksResult, error) {
	page := guardedpages.ListTasksPage{Items: h.tasks, NextCursor: h.answer(), Total: guardedTotal}

	return guardedpages.ListTasksResponse200{Body: page}, nil
}

func (h *guardedPages) FindTasks(context.Context, guardedpages.FindTasksInput) (guardedpages.FindTasksResult, error) {
	page := guardedpages.FindTasksPage{Items: h.tasks, NextCursor: h.answer(), Total: guardedTotal}

	return guardedpages.FindTasksResponse200{Body: page}, nil
}

func (h *guardedPages) ExploreTasks(
	context.Context, guardedpages.ExploreTasksInput,
) (guardedpages.ExploreTasksResult, error) {
	page := guardedpages.ExploreTasksPage{Items: h.tasks, NextCursor: h.answer(), Total: guardedTotal}

	return guardedpages.ExploreTasksResponse200{Body: page}, nil
}

// guardedHooks answers each right by the id it is asked of, Allow where a test sets nothing, and keeps the questions.
type guardedHooks struct {
	refusals map[string]error
	asked    []string
	// client replaces the context of the request, where it is set.
	client context.Context
}

func (h *guardedHooks) AuthenticateUser(
	c *http.Request, _ guardedpages.AuthenticateUserRequest,
) (*schemas.UserPrincipal, error) {
	if h.client != nil {
		*c = *c.WithContext(h.client)
	}

	return &schemas.UserPrincipal{UserID: userID}, nil
}

func (h *guardedHooks) ResolveChannel(
	_ *http.Request, req guardedpages.ResolveChannelRequest,
) (*seampact.ResolvedScope, error) {
	return &seampact.ResolvedScope{ID: req.ID}, nil
}

func (h *guardedHooks) DecideRightTasksSeeEffort(
	c *http.Request, req guardedpages.DecideRightTasksSeeEffortRequest,
) (seampact.Decision, error) {
	return h.decide(c, req.Purpose, req.SubjectID)
}

func (h *guardedHooks) DecideRightTasksSeeStep(
	c *http.Request, req guardedpages.DecideRightTasksSeeStepRequest,
) (seampact.Decision, error) {
	return h.decide(c, req.Purpose, req.SubjectID)
}

func (h *guardedHooks) decide(c *http.Request, purpose seampact.Purpose, subjectID string) (seampact.Decision, error) {
	h.asked = append(h.asked, purpose.Pointer+" "+subjectID)

	if err := errors.Join(c.Context().Err(), h.refusals[subjectID]); err != nil {
		return seampact.Undecided, err
	}

	return seampact.Allow, nil
}

// guardedQuestions are the questions of a page of guardedTasks.
func guardedQuestions() []string {
	return []string{
		"/x~1y " + taskID, "/x~1y " + otherTaskID, "/steps/*/a~0b " + stepID, "/steps/*/a~0b " + otherStepID,
	}
}

func (h *guardedHooks) assertAsked(t *testing.T, want ...string) {
	t.Helper()

	if !slices.Equal(h.asked, want) {
		t.Errorf("the rights asked are %q, want %q", h.asked, want)
	}
}

// guardedDoor is a generated function that serves one operation of the package guardedpages.
type guardedDoor func(
	c *http.Request, x *seampact.Exchange, handlers guardedpages.Handlers, hooks guardedpages.Hooks,
	store seampact.IdempotencyStore, rules guardedpages.InputRules,
) (seampact.StoredResponse, error)

// guardedApp serves the package guardedpages.
type guardedApp struct {
	handlers *guardedPages
	hooks    *guardedHooks
	store    *claimStore
}

func (a guardedApp) reply(t *testing.T, sent accessRequest, door guardedDoor) (seampact.StoredResponse, []error) {
	t.Helper()

	operation := operationNamed(t, guardedpages.Operations(), sent.operation)
	sent.query = "limit=2"

	return servedReplyOf(t, guardedpages.API(), operation, sent, func(c *http.Request, x *seampact.Exchange) (seampact.StoredResponse, error) {
		return door(c, x, a.handlers, a.hooks, a.store, guardedpages.InputRules{})
	})
}

func guardedList() accessRequest {
	return accessRequest{operation: "listTasks", path: tasksPath, headers: bearer()}
}

func guardedFind() accessRequest { return writeRequest("findTasks", tasksPath+"/find", "") }

// assertGuardedPage wants the body, and the link and the total as the handler gave them.
func assertGuardedPage(t *testing.T, reply seampact.StoredResponse, unexpected []error, body string) {
	t.Helper()

	assertPage(t, reply, unexpected, wantedPage{body: body, link: guardedLink})
	assertHeader(t, reply, "X-Total-Count", "41")
}

// TestEachItemOfAPageIsAskedByItsOwnID: what one item loses, another keeps; the page itself is that of the handler.
func TestEachItemOfAPageIsAskedByItsOwnID(t *testing.T) {
	denied := guardedpages.APIForbiddenError{}

	tests := map[string]struct {
		refusals map[string]error
		body     string
	}{
		"everything allowed": {
			nil,
			guardedPageJSON(guardedTaskJSON(taskID, stepID, true, true), guardedTaskJSON(otherTaskID, otherStepID, true, true)),
		},
		"one item denied": {
			map[string]error{otherTaskID: denied},
			guardedPageJSON(guardedTaskJSON(taskID, stepID, true, true), guardedTaskJSON(otherTaskID, otherStepID, false, true)),
		},
		"a step of the other item denied": {
			map[string]error{stepID: denied},
			guardedPageJSON(guardedTaskJSON(taskID, stepID, true, false), guardedTaskJSON(otherTaskID, otherStepID, true, true)),
		},
		"everything denied": {
			map[string]error{taskID: denied, otherTaskID: denied, stepID: denied, otherStepID: denied},
			guardedPageJSON(guardedTaskJSON(taskID, stepID, false, false), guardedTaskJSON(otherTaskID, otherStepID, false, false)),
		},
	}

	for name, test := range tests {
		t.Run(name, func(t *testing.T) {
			tasks, hooks := guardedTasks(), &guardedHooks{refusals: test.refusals}
			app := guardedApp{handlers: &guardedPages{tasks: tasks}, hooks: hooks}

			reply, unexpected := app.reply(t, guardedList(), guardedpages.ServeListTasks)

			assertGuardedPage(t, reply, unexpected, test.body)
			hooks.assertAsked(t, guardedQuestions()...)

			for _, task := range tasks {
				if task.XY == nil || task.Steps[0].AB == nil {
					t.Errorf("the task %s of the app has lost a member", task.TaskID)
				}
			}
		})
	}
}

// TestAPageWithoutAGuardedMemberAsksNothing: neither no item at all nor items that lack the members ask a right.
func TestAPageWithoutAGuardedMemberAsksNothing(t *testing.T) {
	plain := guardedTasks()[:1]
	plain[0].XY, plain[0].Steps = nil, nil

	tests := map[string]struct {
		tasks []schemas.Task
		body  string
	}{
		"a nil list":           {nil, guardedPageJSON()},
		"an empty list":        {[]schemas.Task{}, guardedPageJSON()},
		"an item without them": {plain, guardedPageJSON(taskJSON(taskID, ""))},
	}

	for name, test := range tests {
		t.Run(name, func(t *testing.T) {
			hooks := &guardedHooks{}
			app := guardedApp{handlers: &guardedPages{tasks: test.tasks}, hooks: hooks}

			reply, unexpected := app.reply(t, guardedList(), guardedpages.ServeListTasks)

			assertGuardedPage(t, reply, unexpected, test.body)
			hooks.assertAsked(t)
		})
	}
}

// TestAGuestSeesInAPageOnlyWhatARightGivesGuests: the right of x/y is not open to guests, that of a step is.
func TestAGuestSeesInAPageOnlyWhatARightGivesGuests(t *testing.T) {
	refusals := map[string]error{otherStepID: guardedpages.APIForbiddenError{}}
	explore := accessRequest{operation: "exploreTasks", path: tasksPath + "/explore"}

	hooks := &guardedHooks{refusals: refusals}
	app := guardedApp{handlers: &guardedPages{tasks: guardedTasks()}, hooks: hooks}

	reply, unexpected := app.reply(t, explore, guardedpages.ServeExploreTasks)

	assertGuardedPage(t, reply, unexpected,
		guardedPageJSON(guardedTaskJSON(taskID, stepID, false, true), guardedTaskJSON(otherTaskID, otherStepID, false, false)))
	hooks.assertAsked(t, guardedQuestions()[2:]...)

	explore.headers = bearer()
	hooks = &guardedHooks{refusals: refusals}
	app.hooks = hooks

	reply, unexpected = app.reply(t, explore, guardedpages.ServeExploreTasks)

	assertGuardedPage(t, reply, unexpected,
		guardedPageJSON(guardedTaskJSON(taskID, stepID, true, true), guardedTaskJSON(otherTaskID, otherStepID, true, false)))
	hooks.assertAsked(t, guardedQuestions()...)
}

// TestNothingOfAPageIsSentWhenARightCannotBeDecided: the last question of the page fails.
func TestNothingOfAPageIsSentWhenARightCannotBeDecided(t *testing.T) {
	broken := errors.New("the rights are down")
	hooks, store := &guardedHooks{refusals: map[string]error{otherStepID: broken}}, &claimStore{}
	app := guardedApp{handlers: &guardedPages{tasks: guardedTasks()}, hooks: hooks, store: store}

	reply, unexpected := app.reply(t, guardedFind(), guardedpages.ServeFindTasks)

	assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
	assertReports(t, unexpected, 1)
	assertStoreCalls(t, store, "begin", "abandon")
	hooks.assertAsked(t, guardedQuestions()...)

	if !errors.Is(errors.Join(unexpected...), broken) {
		t.Errorf("the reports are %v, want the error of the hook", unexpected)
	}

	for _, name := range []string{"Link", "X-Total-Count"} {
		assertHeader(t, reply, name, "")
	}

	if bytes.Contains(reply.Body, []byte("Ship")) || bytes.Contains(reply.Body, []byte("rights are down")) {
		t.Errorf("the body of the failure is %s", reply.Body)
	}
}

// TestAClientThatLeavesAPageStillHasItDecided: the handler has written, so the key keeps the page as its caller sees it,
// and a retry has that page without a question.
func TestAClientThatLeavesAPageStillHasItDecided(t *testing.T) {
	client, leave := context.WithCancel(t.Context())
	defer leave()

	hooks := &guardedHooks{refusals: map[string]error{otherTaskID: guardedpages.APIForbiddenError{}}, client: client}
	handlers, store := &guardedPages{tasks: guardedTasks(), answering: leave}, &claimStore{}
	app := guardedApp{handlers: handlers, hooks: hooks, store: store}
	body := guardedPageJSON(guardedTaskJSON(taskID, stepID, true, true), guardedTaskJSON(otherTaskID, otherStepID, false, true))

	first, unexpected := app.reply(t, guardedFind(), guardedpages.ServeFindTasks)

	assertGuardedPage(t, first, unexpected, body)
	assertStoreCalls(t, store, "begin", "complete")
	hooks.assertAsked(t, guardedQuestions()...)

	retrying := &guardedHooks{}
	app.hooks = retrying

	retry, unexpected := app.reply(t, guardedFind(), guardedpages.ServeFindTasks)

	assertGuardedPage(t, retry, unexpected, body)
	assertHeader(t, retry, "Idempotency-Replayed", "true")
	retrying.assertAsked(t)

	if handlers.handled != 1 {
		t.Errorf("the handler ran %d times, want 1", handlers.handled)
	}
}
