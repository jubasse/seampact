package seampact

import (
	"errors"
	"fmt"
	"testing"
)

type caller interface{ isCaller() }

type staffCaller struct{ id string }

func (*staffCaller) isCaller() {}

func TestDecide(t *testing.T) {
	denied := lockedError{api: "tasks", code: "tasks.locked"}

	if err := Decide(Allow, nil, "tasks.locked"); err != nil {
		t.Errorf("Allow alone gives %v, want none", err)
	}

	if err := Decide(Undecided, fmt.Errorf("closed: %w", denied), "tasks.locked"); !isDenial(err) {
		t.Errorf("a code of the requirement gives %v, want a denial", err)
	}

	for _, test := range []struct {
		name     string
		decision Decision
		err      error
		want     error
	}{
		{"no answer", Undecided, nil, errNoAnswer},
		{"an unknown decision", Decision(7), nil, errNoAnswer},
		{"an allowance and a denial", Allow, denied, errTwoAnswers},
		{"an unknown error", Undecided, errDatabase, errDatabase},
		{"a code of the operation the requirement does not list", Undecided, lockedError{api: "tasks", code: "tasks.notFound"}, nil},
	} {
		t.Run(test.name, func(t *testing.T) {
			assertHookError(t, Decide(test.decision, test.err, "tasks.locked"), test.want)
		})
	}
}

func TestDecide_TheDenialOfAnotherAPI(t *testing.T) {
	assertHookError(t, Decide(Undecided, lockedError{api: "billing", code: "tasks.locked"}, "tasks.locked"), nil)
}

func TestAnswered(t *testing.T) {
	denied := lockedError{api: "tasks", code: "tasks.locked"}
	staff := &staffCaller{id: "u_1"}

	if answer, err := Answered(staff, nil); answer != staff || err != nil {
		t.Errorf("got %v and %v, want the hook's answer", answer, err)
	}

	if answer, err := Answered[caller](staff, nil); answer != staff || err != nil {
		t.Errorf("got %v and %v, want the variant", answer, err)
	}

	if _, err := Answered((*staffCaller)(nil), denied, "tasks.locked"); !isDenial(err) {
		t.Errorf("got %v, want a denial", err)
	}

	for _, test := range []struct {
		name   string
		answer caller
		err    error
		want   error
	}{
		{"no answer", nil, nil, errNoAnswer},
		{"a variant that is nil", (*staffCaller)(nil), nil, errNoAnswer},
		{"an answer and a denial", staff, denied, errTwoAnswers},
		{"an unknown error", nil, errDatabase, errDatabase},
	} {
		t.Run(test.name, func(t *testing.T) {
			answer, err := Answered(test.answer, test.err, "tasks.locked")
			if answer != nil {
				t.Errorf("got the answer %v beside an error", answer)
			}

			assertHookError(t, err, test.want)
		})
	}
}

func isDenial(err error) bool {
	api, update := tasksAPI()
	failure := api.failure(update, err)

	return failure.reply.Status == 409 && failure.unexpected == nil
}

// assertHookError wants the api's 500, and the app's own error inside what is reported.
func assertHookError(t *testing.T, err, want error) {
	t.Helper()

	api, update := tasksAPI()
	failure := api.failure(update, err)

	if failure.reply.Status != 500 || failure.unexpected == nil {
		t.Errorf("%v: got the status %d and the unexpected error %v, want a reported 500", err, failure.reply.Status, failure.unexpected)
	}

	if want != nil && !errors.Is(failure.unexpected, want) {
		t.Errorf("got %v, want %v inside", failure.unexpected, want)
	}
}
