package familytest_test

import (
	"context"
	"encoding/json/v2"
	"errors"
	"net/http"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

// inputRule is the app's own rule of a part of a request.
type inputRule[Part any] func(ctx context.Context, part Part) ([]seampact.Violation, error)

func refuses[Part any](rule, pointer string) inputRule[Part] {
	return func(context.Context, Part) ([]seampact.Violation, error) {
		return []seampact.Violation{{Rule: rule, Pointer: pointer}}, nil
	}
}

func fails[Part any](context.Context, Part) ([]seampact.Violation, error) {
	return nil, errStoreDown
}

func neverAsked[Part any](t *testing.T) inputRule[Part] {
	t.Helper()

	return func(_ context.Context, part Part) ([]seampact.Violation, error) {
		t.Errorf("the rule is asked with %+v", part)

		return nil, nil
	}
}

// changes lets its part in, once change wrote in it, and counts itself in asked.
func changes[Part any](asked *int, change func(part *Part)) inputRule[Part] {
	return func(_ context.Context, part Part) ([]seampact.Violation, error) {
		*asked++

		change(&part)

		return nil, nil
	}
}

func assertRefusedBy(t *testing.T, reply seampact.StoredResponse, want ...seampact.Violation) {
	t.Helper()

	var body struct {
		Issues []seampact.Violation `json:"issues"`
	}

	if err := json.Unmarshal(reply.Body, &body, json.MatchCaseInsensitiveNames(true)); err != nil {
		t.Fatalf("the body %q is not JSON: %v", reply.Body, err)
	}

	if !slices.Equal(body.Issues, want) {
		t.Errorf("the issues are %+v, want %+v", body.Issues, want)
	}
}

func TestARuleOfTheAppRefusesTheBody(t *testing.T) {
	rules := calls.InputRules{CreateTask: calls.CreateTaskInputRules{
		Body: func(_ context.Context, body schemas.CreateTask) ([]seampact.Violation, error) {
			if body.Title == "Taken" {
				return []seampact.Violation{{Rule: "title_taken", Pointer: "/title"}}, nil
			}

			return nil, nil
		},
	}}
	check := withRules(calls.CheckCreateTaskInput, rules)

	refused := servedAccess(t, writeRequest("createTask", tasksPath, `{"title":"Taken"}`), check, &scriptedHooks{})

	assertStopped(t, refused, http.StatusBadRequest, "api.schema_invalid")
	assertRefusedBy(t, refused.response, seampact.Violation{Rule: "app.title_taken", Pointer: "/title"})

	assertLetIn(t, servedAccess(t, writeRequest("createTask", tasksPath, `{"title":"Free"}`), check, &scriptedHooks{}))
}

func TestTheRulesOfTheAppRefuseInOneAnswer(t *testing.T) {
	t.Run("path, headers, body", func(t *testing.T) {
		rules := calls.InputRules{CreateTask: calls.CreateTaskInputRules{
			Path:    refuses[calls.CreateTaskPath]("closed", "/channelId"),
			Headers: refuses[calls.CreateTaskHeaders]("reused", "/idempotency-key"),
			Body:    refuses[schemas.CreateTask]("taken", "/title"),
		}}
		sent := writeRequest("createTask", tasksPath, `{"title":"Taken"}`)

		reply := servedAccess(t, sent, withRules(calls.CheckCreateTaskInput, rules), &scriptedHooks{})

		assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
		assertRefusedBy(t, reply.response,
			seampact.Violation{Rule: "app.closed", Pointer: "/channelId"},
			seampact.Violation{Rule: "app.reused", Pointer: "/idempotency-key"},
			seampact.Violation{Rule: "app.taken", Pointer: "/title"},
		)
	})

	t.Run("path, query", func(t *testing.T) {
		rules := calls.InputRules{ListTasks: calls.ListTasksInputRules{
			Path:  refuses[calls.ListTasksPath]("closed", "/channelId"),
			Query: refuses[calls.ListTasksQuery]("too_many", "/limit"),
		}}
		sent := accessRequest{operation: "listTasks", path: tasksPath, headers: bearer()}

		reply := servedAccess(t, sent, withRules(calls.CheckListTasksInput, rules), &scriptedHooks{})

		assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
		assertRefusedBy(t, reply.response,
			seampact.Violation{Rule: "app.closed", Pointer: "/channelId"},
			seampact.Violation{Rule: "app.too_many", Pointer: "/limit"},
		)
	})
}

func TestARequestWithoutARuleOfTheAppIsLetIn(t *testing.T) {
	sent := writeRequest("createTask", tasksPath, `{"title":"Ship"}`)

	input := assertLetIn(t, servedAccess(t, sent, noRules(calls.CheckCreateTaskInput), &scriptedHooks{}))

	if input.Body.Title != "Ship" {
		t.Errorf("the handler gets the title %q", input.Body.Title)
	}
}

func TestAFailingRuleOfTheAppIsUnexpected(t *testing.T) {
	for name, rules := range map[string]calls.CreateTaskInputRules{
		"on the path": {
			Path: fails[calls.CreateTaskPath], Headers: neverAsked[calls.CreateTaskHeaders](t), Body: neverAsked[schemas.CreateTask](t),
		},
		"on the headers": {Headers: fails[calls.CreateTaskHeaders], Body: neverAsked[schemas.CreateTask](t)},
		"on the body, after a refusal": {
			Path: refuses[calls.CreateTaskPath]("closed", "/channelId"), Body: fails[schemas.CreateTask],
		},
	} {
		t.Run(name, func(t *testing.T) {
			check := withRules(calls.CheckCreateTaskInput, calls.InputRules{CreateTask: rules})
			reply := servedAccess(t, writeRequest("createTask", tasksPath, `{"title":"Ship"}`), check, &scriptedHooks{})

			assertStopped(t, reply, http.StatusInternalServerError, "api.internal")

			if !errors.Is(errors.Join(reply.unexpected...), errStoreDown) {
				t.Errorf("the app gets the reports %v, want its own error", reply.unexpected)
			}

			if answer := string(reply.response.Body); strings.Contains(answer, errStoreDown.Error()) {
				t.Errorf("the answer tells the failure: %s", answer)
			}
		})
	}
}

// assertUnchanged tells whether the handler gets the input of a request without a rule, once rules changed theirs.
func assertUnchanged[Input any](
	t *testing.T, sent accessRequest, check ruledSteps[Input], rules calls.InputRules, hooks calls.Hooks,
) {
	t.Helper()

	want := assertLetIn(t, servedAccess(t, sent, noRules(check), hooks))
	got := assertLetIn(t, servedAccess(t, sent, withRules(check, rules), hooks))

	if !reflect.DeepEqual(got, want) {
		t.Errorf("the handler gets %+v, want %+v", got, want)
	}
}

func TestARuleOfTheAppNeverChangesTheInput(t *testing.T) {
	deputy := "deputy-1"
	hooks := &scriptedHooks{authenticateUser: func() (*schemas.UserPrincipal, error) {
		return &schemas.UserPrincipal{UserID: userID, DeputyID: &deputy}, nil
	}}

	t.Run("a list and a pointer of the query, a list in the body", func(t *testing.T) {
		asked := 0
		sent := searchRequest("&since=2026-01-02T03:04:05Z&labels=red&note="+userID, `{"text":"deputy-1","states":["open"]}`)

		assertUnchanged(t, sent, calls.CheckSearchTasksInput, calls.InputRules{SearchTasks: calls.SearchTasksInputRules{
			Path:  changes(&asked, func(path *calls.SearchTasksPath) { path.ChannelID = userID }),
			Query: changes(&asked, func(query *calls.SearchTasksQuery) { query.Labels[0], *query.Since = "blue", time.Time{} }),
			Body:  changes(&asked, func(body *schemas.TaskQuery) { body.States[0] = schemas.TaskStateDone }),
		}}, hooks)
		assertRulesAsked(t, asked, 3)
	})

	t.Run("a pointer in the body", func(t *testing.T) {
		asked := 0
		sent := writeRequest("updateTask", tasksPath+"/"+taskID, `{"title":"Ship","expectedVersion":1,"reauthToken":"token-2"}`)

		assertUnchanged(t, sent, calls.CheckUpdateTaskInput, calls.InputRules{UpdateTask: calls.UpdateTaskInputRules{
			Body: changes(&asked, func(body *schemas.UpdateTask) { *body.Title = "Sink" }),
		}}, hooks)
		assertRulesAsked(t, asked, 1)
	})

	t.Run("a JSON object in the body", func(t *testing.T) {
		asked := 0
		sent := accessRequest{
			operation: "payments", path: "/api/v1/hooks/payments", headers: map[string]string{"Stripe-Signature": "t=1,v1=00"},
			body: `{"id":"event-1","type":"paid","data":{"amount":1}}`,
		}

		assertUnchanged(t, sent, calls.CheckPaymentsInput, calls.InputRules{Payments: calls.PaymentsInputRules{
			Body: changes(&asked, func(body *schemas.PaymentEvent) { copy(body.Data, `{"refund":1}`) }),
		}}, hooks)
		assertRulesAsked(t, asked, 1)
	})

	t.Run("a list as the body", func(t *testing.T) {
		asked := 0
		sent := writeRequest("importTasks", tasksPath+"/import", `[{"title":"First"},{"title":"Second"}]`)

		assertUnchanged(t, sent, calls.CheckImportTasksInput, calls.InputRules{ImportTasks: calls.ImportTasksInputRules{
			Body: changes(&asked, func(body *[]schemas.CreateTask) { (*body)[1].Title = "Last" }),
		}}, hooks)
		assertRulesAsked(t, asked, 1)
	})
}

func assertRulesAsked(t *testing.T, asked, want int) {
	t.Helper()

	if asked != want {
		t.Errorf("%d rules are asked, want %d", asked, want)
	}
}

func TestARuleOfTheAppIsAskedLast(t *testing.T) {
	t.Run("after the checks of the body", func(t *testing.T) {
		check := withRules(calls.CheckCreateTaskInput, calls.InputRules{CreateTask: calls.CreateTaskInputRules{
			Path: neverAsked[calls.CreateTaskPath](t), Body: neverAsked[schemas.CreateTask](t),
		}})

		reply := servedAccess(t, writeRequest("createTask", tasksPath, `{"title":""}`), check, &scriptedHooks{})

		assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
		assertIssues(t, reply.response, "/title")
	})

	t.Run("after the right of a restricted member", func(t *testing.T) {
		check := withRules(calls.CheckCreateTaskInput, calls.InputRules{CreateTask: calls.CreateTaskInputRules{
			Path: neverAsked[calls.CreateTaskPath](t), Body: neverAsked[schemas.CreateTask](t),
		}})
		hooks := &scriptedHooks{decideEffort: denies[seampact.Decision](calls.APIForbiddenError{})}

		reply := servedAccess(t, writeRequest("createTask", tasksPath, `{"title":"Hard","effort":3}`), check, hooks)

		assertStopped(t, reply, http.StatusForbidden, "api.forbidden")
	})

	t.Run("after the values bound to the caller", func(t *testing.T) {
		check := withRules(calls.CheckAssignTaskInput, calls.InputRules{AssignTask: calls.AssignTaskInputRules{
			Path: neverAsked[calls.AssignTaskPath](t), Body: neverAsked[schemas.AssignTaskInput](t),
		}})
		sent := writeRequest("assignTask", tasksPath+"/"+taskID+"/assign", `{"userId":"`+otherUserID+`"}`)

		assertBound(t, servedAccess(t, sent, check, &scriptedHooks{}), false)
	})
}
