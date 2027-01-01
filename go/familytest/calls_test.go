package familytest_test

import (
	"bytes"
	"encoding/json/v2"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

// printedEverywhere is the text of value under each verb and in both logs of slog.
func printedEverywhere(value any) string {
	var printed bytes.Buffer

	for _, verb := range []string{"%v", "%+v", "%#v", "%d", "%s", "%q"} {
		fmt.Fprintf(&printed, verb+"\n", value)
	}

	slog.New(slog.NewJSONHandler(&printed, nil)).Info("", "value", value)
	slog.New(slog.NewTextHandler(&printed, nil)).Info("", "value", value)

	return printed.String()
}

func TestCalls_AReplyHasTheStatusTheHeadersAndTheBody(t *testing.T) {
	task := schemas.Task{State: schemas.TaskStateOpen}
	created := calls.CreateTaskResponse201{Body: task, Location: "/tasks/1", XRank: new(int64(7)), XFirst: new(false)}

	reply, err := calls.ReplyCreateTaskResult(created)
	if err != nil {
		t.Fatal(err)
	}

	for name, want := range map[string]string{"Location": "/tasks/1", "X-Rank": "7", "X-First": "false"} {
		if got := reply.Header.Get(name); got != want {
			t.Errorf("got the header %s %q, want %q", name, got, want)
		}
	}

	if _, isRestricted := reply.Body.(*seampact.RestrictedBody); reply.Status != 201 || !isRestricted {
		t.Errorf("got %d with a %T", reply.Status, reply.Body)
	}

	created.XRank, created.XFirst = nil, nil

	reply, err = calls.ReplyCreateTaskResult(&created)
	if err != nil || len(reply.Header) != 1 {
		t.Errorf("without the optional headers: got %v, %v", reply.Header, err)
	}

	reply, err = calls.ReplyPurgeTaskResult(calls.PurgeTaskResponse204{})
	if err != nil || reply.Status != 204 || reply.Body != nil {
		t.Errorf("without a body: got %v, %v", reply, err)
	}
}

func TestCalls_AReplyIsCheckedInAListAndInATable(t *testing.T) {
	valid := schemas.Task{State: schemas.TaskStateOpen}
	wrong := schemas.Task{State: "secret"}

	_, listed := calls.ReplyListTasksResult(calls.ListTasksResponse200{Body: []schemas.Task{valid, wrong}})
	_, inTable := calls.ReplyGetTasksBatchResult(calls.GetTasksBatchResponse200{Body: map[string]schemas.Task{"a": valid, "b": wrong}})
	_, single := calls.ReplyGetTaskResult(calls.GetTaskResponse200{Body: wrong})

	for want, err := range map[string]error{
		"the body of the 200 of listTasks at #/1/state":               listed,
		"a member of the body of the 200 of getTasksBatch at #/state": inTable,
		"the body of the 200 of getTask at #/state":                   single,
	} {
		if err == nil || err.Error() != want+": the value is not in the enum TaskState" {
			t.Errorf("got the error %v, want the start %q", err, want)
		}
	}
}

func TestCalls_ACopySharesNothingWithTheQuery(t *testing.T) {
	since := time.Unix(1, 0)
	query := calls.SearchTasksQuery{Labels: []string{"a"}, Since: &since, Note: seampact.Some("n")}
	copied := calls.CloneSearchTasksQuery(query)

	copied.Labels[0] = "b"
	*copied.Since = time.Unix(2, 0)

	if query.Labels[0] != "a" || !query.Since.Equal(time.Unix(1, 0)) || copied.Note != query.Note {
		t.Errorf("the copy reached the query: %v %v", query.Labels, query.Since)
	}
}

func TestCalls_TheTagsHoldTheWireNames(t *testing.T) {
	for want, value := range map[string]any{
		`{"channelId":"c","taskId":"t"}`:     calls.GetTaskPath{ChannelID: "c", TaskID: "t"},
		`{"count":0,"token":""}`:             calls.SearchTasksQuery{},
		`{"count":0,"note":null,"token":""}`: calls.SearchTasksQuery{Note: seampact.Null[string]()},
	} {
		written, err := json.Marshal(value)
		if err != nil || string(written) != want {
			t.Errorf("got %s, %v, want %s", written, err, want)
		}
	}
}

func TestCalls_NoTextAndNoLogHoldsASecret(t *testing.T) {
	principal := schemas.UserPrincipal{UserID: secretText}
	scope := seampact.ResolvedScope{ID: secretText, Value: secretText}
	query := calls.SearchTasksQuery{Token: secretText, Labels: []string{shownText}}
	scopes := calls.SearchTasksScopes{Channel: scope}
	key := schemas.Key{Name: shownText, Secret: secretText}

	for name, value := range map[string]any{
		"an input":           calls.SearchTasksInput{Query: query, Principal: principal, Scopes: scopes},
		"a query":            query,
		"the scopes":         scopes,
		"an optional caller": calls.GetChannelInput{Principal: &principal},
		"a signed body":      calls.PaymentsInput{Body: schemas.PaymentEvent{ID: secretText}},
		"a response":         calls.GetDraftResponse200{Body: key},
		"an error":           calls.KeySealedError{Params: key},
	} {
		printed := printedEverywhere(value)

		if strings.Contains(printed, secretText) || strings.Contains(printed, "PANIC") {
			t.Errorf("%s prints %s", name, printed)
		}
	}
}

// Under %#v and %d, fmt prints the unexported fields of a wrapping error without a call to their methods.
func TestCalls_AWrappedErrorKeepsItsSecretFromAMessageAndALog(t *testing.T) {
	wrapped := fmt.Errorf("sealed: %w", calls.KeySealedError{Params: schemas.Key{Secret: secretText}})

	var printed bytes.Buffer

	fmt.Fprintf(&printed, "%v %+v %s %q", wrapped, wrapped, wrapped, wrapped)
	slog.New(slog.NewJSONHandler(&printed, nil)).Info("", "error", wrapped)
	slog.New(slog.NewTextHandler(&printed, nil)).Info("", "error", wrapped)

	if strings.Contains(printed.String(), secretText) {
		t.Errorf("got %s", printed.String())
	}
}

func TestCalls_AnErrorDescribesItself(t *testing.T) {
	key := schemas.Key{Name: shownText}
	wrapped := fmt.Errorf("no access: %w", calls.KeySealedError{Params: key})

	declared, isDeclared := errors.AsType[seampact.ContractError](wrapped)
	if !isDeclared {
		t.Fatal("the error is not one of the contract")
	}

	want := seampact.ErrorDetail{API: "tasks", Code: "key.sealed", Params: key}
	if declared.ContractError() != want || declared.Error() != "key.sealed" {
		t.Errorf("got the error %q with %v", declared, declared.ContractError())
	}

	if detail := (calls.APINotFoundError{}).ContractError(); detail.Code != "api.not_found" || detail.Params != nil {
		t.Errorf("without parameters: got %v", detail)
	}
}
