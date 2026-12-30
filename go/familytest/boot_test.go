package familytest_test

import (
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/seampact/v2"
)

func TestNewNamesEveryProblemInOneError(t *testing.T) {
	err := calls.NewProblems("9.9.9", nil, nil)
	if err == nil {
		t.Fatal("no problem is refused")
	}

	problems := strings.Split(err.Error(), "\n")
	named := []string{"runtime.generated-for-other-version", "implements Handlers", "Options.IdempotencyStore"}

	if len(problems) != len(named) {
		t.Fatalf("%d problems instead of %d: %v", len(problems), len(named), err)
	}

	for position, name := range named {
		if !strings.Contains(problems[position], name) {
			t.Errorf("the problem %d does not name %q: %s", position, name, problems[position])
		}
	}

	if !strings.Contains(problems[2], "createTask") {
		t.Errorf("no idempotent operation is named: %s", problems[2])
	}
}

func TestNewRefusesANilPointer(t *testing.T) {
	err := calls.NewProblems(seampact.Version, (*app)(nil), (*refusingStore)(nil))

	for _, name := range []string{"implements Handlers", "Options.IdempotencyStore"} {
		if err == nil || !strings.Contains(err.Error(), name) {
			t.Errorf("a nil pointer passes for %q: %v", name, err)
		}
	}
}

func TestNewAcceptsWhatItNeeds(t *testing.T) {
	if err := calls.NewProblems(seampact.Version, app{}, refusingStore{}); err != nil {
		t.Errorf("unexpected problem: %v", err)
	}
}
