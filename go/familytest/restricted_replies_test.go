package familytest_test

import (
	"bytes"
	"context"
	"errors"
	"net/http"
	"slices"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

const (
	otherTaskID = "20000000-0000-4000-8000-000000000002"
	// largeEffort is past the integers a float64 holds.
	largeEffort     = int64(9007199254740993)
	largeEffortText = `"effort":9007199254740993`
	deputyID        = "deputy-1"
)

// effortHooks answers for the effort of each task by its id, Allow where a test sets nothing, and keeps what the hook
// was asked with.
type effortHooks struct {
	scriptedHooks

	refusals map[string]error
	efforts  []calls.DecideRightTasksSeeEffortRequest

	stateRefusal error
	states       []calls.DecideRightTasksSeeStateRequest
}

func (h *effortHooks) DecideRightTasksSeeState(
	_ *http.Request, req calls.DecideRightTasksSeeStateRequest,
) (seampact.Decision, error) {
	h.states = append(h.states, req)

	if h.stateRefusal != nil {
		return seampact.Undecided, h.stateRefusal
	}

	return seampact.Allow, nil
}

func (h *effortHooks) DecideRightTasksSeeEffort(
	_ *http.Request, req calls.DecideRightTasksSeeEffortRequest,
) (seampact.Decision, error) {
	h.efforts = append(h.efforts, req)

	if err := h.refusals[req.SubjectID]; err != nil {
		return seampact.Undecided, err
	}

	return seampact.Allow, nil
}

func deniesTask(id string) *effortHooks {
	return &effortHooks{refusals: map[string]error{id: calls.APIForbiddenError{}}}
}

func (h *effortHooks) assertAsked(t *testing.T, want ...string) {
	t.Helper()

	got := make([]string, 0, len(h.efforts))
	for _, request := range h.efforts {
		got = append(got, request.SubjectID)
	}

	if !slices.Equal(got, want) {
		t.Errorf("the hook is asked of %v, want %v", got, want)
	}
}

// repliedTasks answers every operation with its tasks, once change has run on the input of a batch.
type repliedTasks struct {
	app

	tasks  []schemas.Task
	change func(in calls.GetTasksBatchInput)
}

func (h repliedTasks) CreateTask(context.Context, calls.CreateTaskInput) (calls.CreateTaskResult, error) {
	return calls.CreateTaskResponse201{Body: h.tasks[0], Location: shippedTaskPath}, nil
}

func (h repliedTasks) ListTasks(context.Context, calls.ListTasksInput) (calls.ListTasksResult, error) {
	return calls.ListTasksResponse200{Body: h.tasks}, nil
}

func (h repliedTasks) SearchTasks(context.Context, calls.SearchTasksInput) (calls.SearchTasksResult, error) {
	return calls.SearchTasksResponse200{Body: schemas.TaskSearchResult{Items: h.tasks}}, nil
}

func (h repliedTasks) GetTask(context.Context, calls.GetTaskInput) (calls.GetTaskResult, error) {
	return calls.GetTaskResponse200{Body: h.tasks[0]}, nil
}

func (h repliedTasks) ReadTask(context.Context, calls.ReadTaskInput) (calls.ReadTaskResult, error) {
	return calls.ReadTaskResponse200{Body: h.tasks[0]}, nil
}

func (h repliedTasks) AssignTask(context.Context, calls.AssignTaskInput) (calls.AssignTaskResult, error) {
	return calls.AssignTaskResponse200{Body: h.tasks[0]}, nil
}

func (h repliedTasks) GetTasksBatch(
	_ context.Context, in calls.GetTasksBatchInput,
) (calls.GetTasksBatchResult, error) {
	if h.change != nil {
		h.change(in)
	}

	return calls.GetTasksBatchResponse200{Body: h.table()}, nil
}

func (h repliedTasks) PreviewTasks(context.Context, calls.PreviewTasksInput) (calls.PreviewTasksResult, error) {
	return calls.PreviewTasksResponse200{Body: h.table()}, nil
}

// table is the tasks by their id.
func (h repliedTasks) table() map[string]schemas.Task {
	table := map[string]schemas.Task{}
	for _, task := range h.tasks {
		table[task.TaskID] = task
	}

	return table
}

func taskWithEffort(id string) schemas.Task {
	task := shippedTask()
	task.TaskID = id
	task.Effort = new(largeEffort)

	return task
}

func taskJSON(id, effort string) string {
	if effort != "" {
		effort += ","
	}

	return `{"taskId":"` + id + `","title":"Ship","state":"open",` + effort + `"version":1,"createdAt":"2027-01-01T00:00:00Z"}`
}

func userWithDeputy() (*schemas.UserPrincipal, error) {
	return &schemas.UserPrincipal{UserID: userID, DeputyID: new(deputyID)}, nil
}

func creation() accessRequest { return writeRequest("createTask", tasksPath, shipTask) }

func TestAMemberOfAReplyIsSentToACallerWithItsRight(t *testing.T) {
	withoutEffort := shippedTask()
	broken := errors.New("the rights are down")

	tests := map[string]struct {
		task   schemas.Task
		hooks  *effortHooks
		asked  []string
		status int
		body   string
	}{
		"allowed": {
			taskWithEffort(taskID), &effortHooks{},
			[]string{taskID},
			http.StatusCreated, `{"data":` + taskJSON(taskID, largeEffortText) + `}`,
		},
		"denied, so absent and not null": {
			taskWithEffort(taskID), deniesTask(taskID),
			[]string{taskID},
			http.StatusCreated, `{"data":` + taskJSON(taskID, "") + `}`,
		},
		"absent from the value of the app": {
			withoutEffort, deniesTask(taskID), nil,
			http.StatusCreated, `{"data":` + taskJSON(taskID, "") + `}`,
		},
		"a hook that failed": {
			taskWithEffort(taskID), &effortHooks{refusals: map[string]error{taskID: broken}},
			[]string{taskID},
			http.StatusInternalServerError, "",
		},
	}

	for name, test := range tests {
		t.Run(name, func(t *testing.T) {
			store := &claimStore{}
			app := served{handlers: repliedTasks{tasks: []schemas.Task{test.task}}, hooks: test.hooks, store: store}

			reply, unexpected := app.reply(t, creation(), calls.ServeCreateTask)

			test.hooks.assertAsked(t, test.asked...)

			if test.status == http.StatusInternalServerError {
				assertReplyCode(t, reply, test.status, "api.internal")
				assertReports(t, unexpected, 1)
				assertStoreCalls(t, store, "begin", "abandon")

				if !errors.Is(errors.Join(unexpected...), broken) || reply.Header.Get("Location") != "" ||
					bytes.Contains(reply.Body, []byte("Ship")) || bytes.Contains(reply.Body, []byte("rights are down")) {
					t.Errorf("the answer is %v %s with the reports %v", reply.Header, reply.Body, unexpected)
				}

				return
			}

			assertReports(t, unexpected, 0)
			assertStoreCalls(t, store, "begin", "complete")

			if reply.Status != test.status || string(reply.Body) != test.body {
				t.Errorf("the answer is %d %s, want %d %s", reply.Status, reply.Body, test.status, test.body)
			}
		})
	}
}

func TestTheRightOfAMemberOfAReplyIsAskedWithItsCallerAndPlace(t *testing.T) {
	hooks := &effortHooks{}
	app := served{handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID)}}, hooks: hooks, store: &claimStore{}}

	app.reply(t, creation(), calls.ServeCreateTask)
	hooks.assertAsked(t, taskID)

	request := hooks.efforts[0]
	purpose := seampact.Purpose{Pointer: effortPointer, Direction: seampact.FieldOutput}

	if request.Operation != calls.OperationIDCreateTask || request.Purpose != purpose || request.Channel.ID != channelID {
		t.Errorf("the hook is asked for %s, %+v in the channel %q", request.Operation, request.Purpose, request.Channel.ID)
	}

	if request.Principal.UserID != userID {
		t.Error("the hook is not told who calls")
	}
}

// TestEachTaskOfAReplyIsAskedByItsID: one of two tasks keeps its effort.
func TestEachTaskOfAReplyIsAskedByItsID(t *testing.T) {
	kept, hidden := taskJSON(taskID, largeEffortText), taskJSON(otherTaskID, "")

	search := writeRequest("searchTasks", tasksPath+"/search", `{"text":"`+deputyID+`"}`)
	search.query = "count=1&token=token-3&note=" + userID

	tests := map[string]struct {
		sent  accessRequest
		serve servedOperation
		body  string
	}{
		"in a list": {
			accessRequest{operation: "listTasks", path: tasksPath, headers: bearer()},
			calls.ServeListTasks, `[` + kept + `,` + hidden + `]`,
		},
		"in a member of the body": {
			search, calls.ServeSearchTasks, `{"data":{"items":[` + kept + `,` + hidden + `]}}`,
		},
		"in a table": {
			writeRequest("getTasksBatch", tasksPath+"/batch", `{"ids":["`+taskID+`"]}`),
			calls.ServeGetTasksBatch, `{"` + taskID + `":` + kept + `,"` + otherTaskID + `":` + hidden + `}`,
		},
	}

	for name, test := range tests {
		t.Run(name, func(t *testing.T) {
			tasks := []schemas.Task{taskWithEffort(taskID), taskWithEffort(otherTaskID)}
			hooks := deniesTask(otherTaskID)
			hooks.authenticateUser = userWithDeputy
			app := served{handlers: repliedTasks{tasks: tasks}, hooks: hooks, store: &claimStore{}}

			reply, unexpected := app.reply(t, test.sent, test.serve)

			assertReports(t, unexpected, 0)
			hooks.assertAsked(t, taskID, otherTaskID)

			if reply.Status != http.StatusOK || !strings.Contains(string(reply.Body), test.body) {
				t.Errorf("the answer is %d %s, want %s", reply.Status, reply.Body, test.body)
			}

			for _, task := range tasks {
				if task.Effort == nil || *task.Effort != largeEffort {
					t.Errorf("the task %s of the app has lost its effort", task.TaskID)
				}
			}
		})
	}
}

// TestAMemberWhoseRightHasNoSubjectIsHidden: the right of assignTask names a member that holds no text.
func TestAMemberWhoseRightHasNoSubjectIsHidden(t *testing.T) {
	hooks := &effortHooks{}
	app := served{handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID)}}, hooks: hooks, store: &claimStore{}}
	sent := writeRequest("assignTask", shippedTaskPath+"/assign", `{"userId":"`+userID+`"}`)

	reply, unexpected := app.reply(t, sent, calls.ServeAssignTask)

	assertReports(t, unexpected, 0)
	hooks.assertAsked(t)

	if want := `{"data":` + taskJSON(taskID, "") + `}`; reply.Status != http.StatusOK || string(reply.Body) != want {
		t.Errorf("the answer is %d %s, want %s", reply.Status, reply.Body, want)
	}
}

func TestTheTagOfAReplyIsThatOfWhatItsCallerSees(t *testing.T) {
	read := func(hooks *effortHooks, knownTag string) seampact.StoredResponse {
		headers := bearer()
		headers["If-None-Match"] = knownTag
		sent := accessRequest{operation: "getTask", path: shippedTaskPath, headers: headers}
		app := served{handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID)}}, hooks: hooks, store: &claimStore{}}

		reply, unexpected := app.reply(t, sent, calls.ServeGetTask)
		assertReports(t, unexpected, 0)

		return reply
	}

	whole, projected := read(&effortHooks{}, ""), read(deniesTask(taskID), "")
	wholeTag, projectedTag := whole.Header.Get("ETag"), projected.Header.Get("ETag")

	if wholeTag == "" || projectedTag == "" || wholeTag == projectedTag {
		t.Errorf("the tags are %q and, without the effort, %q", wholeTag, projectedTag)
	}

	if reply := read(deniesTask(taskID), wholeTag); reply.Status != http.StatusOK {
		t.Errorf("the tag of the whole task answers %d to a caller who never saw it", reply.Status)
	}

	if reply := read(deniesTask(taskID), projectedTag); reply.Status != http.StatusNotModified {
		t.Errorf("the tag of what the caller saw answers %d, want 304", reply.Status)
	}
}

// TestTheTagOfAVersionNeverHidesWhatItsCallerMaySee: callers with other rights hold the same tag for other bodies.
func TestTheTagOfAVersionNeverHidesWhatItsCallerMaySee(t *testing.T) {
	const versionTag = `"1"`

	allowed, denied := &effortHooks{}, deniesTask(taskID)

	for _, test := range []struct {
		name, ifNoneMatch, effort string
		hooks                     *effortHooks
	}{
		{name: "a caller with the right", ifNoneMatch: versionTag, effort: largeEffortText, hooks: allowed},
		{name: "a caller without it", ifNoneMatch: versionTag, hooks: denied},
		{name: "a weak tag", ifNoneMatch: "W/" + versionTag, effort: largeEffortText, hooks: allowed},
		{name: "any tag", ifNoneMatch: "*", effort: largeEffortText, hooks: allowed},
	} {
		t.Run(test.name, func(t *testing.T) {
			sent := reading()
			sent.headers["If-None-Match"] = test.ifNoneMatch

			app := served{handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID)}}, hooks: test.hooks, store: &claimStore{}}

			reply, unexpected := app.reply(t, sent, calls.ServeReadTask)

			assertReports(t, unexpected, 0)
			assertDerivedHeaders(t, reply, deprecatedHeaders(versionTag))

			if want := `{"data":` + taskJSON(taskID, test.effort) + `}`; reply.Status != http.StatusOK || string(reply.Body) != want {
				t.Errorf("the answer is %d %s, want 200 %s", reply.Status, reply.Body, want)
			}
		})
	}
}

func TestAReplayHasTheMembersOfTheFirstReplyAndAsksNothing(t *testing.T) {
	hooks := deniesTask(taskID)
	app := served{handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID)}}, hooks: hooks, store: &claimStore{}}

	first, _ := app.reply(t, creation(), calls.ServeCreateTask)

	hooks.refusals = nil

	replay, unexpected := app.reply(t, creation(), calls.ServeCreateTask)

	assertReports(t, unexpected, 0)
	hooks.assertAsked(t, taskID)

	if !bytes.Equal(replay.Body, first.Body) || string(first.Body) != `{"data":`+taskJSON(taskID, "")+`}` {
		t.Errorf("the replay is %s, want the first reply without the effort, %s", replay.Body, first.Body)
	}
}

// TestTheHandlerCannotChangeWhoIsAsked: the input of the handler leads to the caller by a pointer.
func TestTheHandlerCannotChangeWhoIsAsked(t *testing.T) {
	hooks := &effortHooks{}
	hooks.authenticateUser = userWithDeputy
	handlers := repliedTasks{
		tasks: []schemas.Task{taskWithEffort(taskID)},
		change: func(in calls.GetTasksBatchInput) {
			*in.Principal.DeputyID = "someone else"
			in.Principal.UserID = "someone else"
		},
	}
	app := served{handlers: handlers, hooks: hooks, store: &claimStore{}}

	_, unexpected := app.reply(t, writeRequest("getTasksBatch", tasksPath+"/batch", `{"ids":["`+taskID+`"]}`), calls.ServeGetTasksBatch)

	assertReports(t, unexpected, 0)
	hooks.assertAsked(t, taskID)

	if asked := hooks.efforts[0].Principal; asked.UserID != userID || *asked.DeputyID != deputyID {
		t.Errorf("the right is asked of the caller %q, deputy %q", asked.UserID, *asked.DeputyID)
	}
}

// TestAGuestSeesOnlyWhatARightGivesGuests: no right lets a guest see the effort, and one may let them see the state.
func TestAGuestSeesOnlyWhatARightGivesGuests(t *testing.T) {
	const state = `"state":"open",`

	whole, withoutEffort := taskJSON(taskID, largeEffortText), taskJSON(taskID, "")
	withoutBoth := strings.Replace(withoutEffort, state, "", 1)
	denied := calls.APIForbiddenError{}

	serves := map[string]servedOperation{
		"preview": calls.ServePreviewTasks,
		"batch":   calls.ServeGetTasksBatch,
	}
	operations := map[string]string{"preview": "previewTasks", "batch": "getTasksBatch"}

	cases := map[string]struct {
		path    string
		isKnown bool
		refusal error
		want    string
	}{
		"anyone":                     {path: "preview", want: withoutEffort},
		"anyone, denied the state":   {path: "preview", refusal: denied, want: withoutBoth},
		"a guest":                    {path: "batch", want: withoutEffort},
		"a guest, denied the state":  {path: "batch", refusal: denied, want: withoutBoth},
		"a caller":                   {path: "batch", isKnown: true, want: whole},
		"a caller, denied the state": {path: "batch", isKnown: true, refusal: denied, want: strings.Replace(whole, state, "", 1)},
	}

	for name, test := range cases {
		t.Run(name, func(t *testing.T) {
			hooks := &effortHooks{stateRefusal: test.refusal}
			app := served{handlers: repliedTasks{tasks: []schemas.Task{taskWithEffort(taskID)}}, hooks: hooks, store: &claimStore{}}
			sent := writeRequest(operations[test.path], tasksPath+"/"+test.path, `{"ids":["`+taskID+`"]}`)

			var wantEfforts []string

			if test.isKnown {
				wantEfforts = []string{taskID}
			} else {
				delete(sent.headers, "Authorization")
			}

			reply, unexpected := app.reply(t, sent, serves[test.path])

			assertReports(t, unexpected, 0)
			hooks.assertAsked(t, wantEfforts...)

			if len(hooks.states) != 1 || (hooks.states[0].Principal != nil) != test.isKnown {
				t.Errorf("the right of the state is asked with %v", hooks.states)
			}

			want := `{"` + taskID + `":` + test.want + `}`
			if reply.Status != http.StatusOK || string(reply.Body) != want {
				t.Errorf("the answer is %d %s, want %s", reply.Status, reply.Body, want)
			}
		})
	}
}
