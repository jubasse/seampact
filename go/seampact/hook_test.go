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

	if err := Decide(Undecided, fmt.Errorf("closed: %w", denied), "tasks.locked"); !isConflictReply(err) {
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

	if _, err := Answered((*staffCaller)(nil), denied, "tasks.locked"); !isConflictReply(err) {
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

func isConflictReply(err error) bool {
	api, update := tasksAPI()
	failure := api.failure(update, err)

	return failure.reply.Status == 409 && failure.unexpected == nil
}

func TestIsDenial(t *testing.T) {
	denied := lockedError{api: "tasks", code: "tasks.locked"}
	_, answeredDenial := Answered[caller](nil, denied, "tasks.locked")
	_, answeredTwice := Answered[caller](&staffCaller{id: "u_1"}, denied, "tasks.locked")

	for _, test := range []struct {
		name string
		err  error
		want bool
	}{
		{"an allowance", Decide(Allow, nil, "tasks.locked"), false},
		{"a code of the requirement", Decide(Undecided, denied, "tasks.locked"), true},
		{"a wrapped code of the requirement", Decide(Undecided, fmt.Errorf("closed: %w", denied), "tasks.locked"), true},
		{"a code the requirement does not list", Decide(Undecided, denied, "tasks.notFound"), false},
		{"an allowance and a denial", Decide(Allow, denied, "tasks.locked"), false},
		{"no answer", Decide(Undecided, nil, "tasks.locked"), false},
		{"an unknown error", Decide(Undecided, errDatabase, "tasks.locked"), false},
		{"an unknown error that wraps a hook failure", fmt.Errorf("again: %w", Decide(Allow, denied, "tasks.locked")), false},
		{"a denied member", DecideField("/digest", Undecided, denied, "tasks.locked"), true},
		{"an allowed member", DecideField("/digest", Allow, nil, "tasks.locked"), false},
		{"a member whose hook failed", DecideField("/digest", Allow, denied, "tasks.locked"), false},
		{"a denied principal", answeredDenial, true},
		{"a principal beside a denial", answeredTwice, false},
	} {
		t.Run(test.name, func(t *testing.T) {
			if got := IsDenial(test.err); got != test.want {
				t.Errorf("got %t for %v, want %t", got, test.err, test.want)
			}
		})
	}
}

func TestIsNil(t *testing.T) {
	for _, test := range []struct {
		name  string
		value any
		want  bool
	}{
		{"nothing", nil, true},
		{"a nil pointer in an interface", caller((*staffCaller)(nil)), true},
		{"a pointer", &staffCaller{id: "u_1"}, false},
		{"a value", staffCaller{}, false},
	} {
		t.Run(test.name, func(t *testing.T) {
			if got := IsNil(test.value); got != test.want {
				t.Errorf("got %t, want %t", got, test.want)
			}
		})
	}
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
