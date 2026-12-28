package seampact

import (
	"context"
	"errors"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
)

type taskPath struct{ taskID string }

// applyTo serves a request whose path the rule reads.
func applyTo(served *boundary, rule func(ctx context.Context, path taskPath) ([]Violation, error)) Outcome {
	return served.serve(func(x *Exchange) (StoredResponse, error) {
		var issues Issues

		if err := x.ApplyRule(&issues, InPath, rule, taskPath{taskID: "7"}); err != nil {
			return StoredResponse{}, err
		}

		if issues.Any() {
			return StoredResponse{}, x.Invalid(&issues)
		}

		return x.Reply(Reply{Status: 204})
	})
}

func TestExchange_ApplyRule(t *testing.T) {
	served := newBoundary(t, `{}`)

	if outcome := applyTo(served, nil); outcome.Response.Status != 204 {
		t.Errorf("without a rule: got %d", outcome.Response.Status)
	}

	accept := func(context.Context, taskPath) ([]Violation, error) { return nil, nil }
	if outcome := applyTo(newBoundary(t, `{}`), accept); outcome.Response.Status != 204 {
		t.Errorf("a rule that accepts: got %d", outcome.Response.Status)
	}

	refused := applyTo(newBoundary(t, `{}`), func(_ context.Context, path taskPath) ([]Violation, error) {
		return []Violation{{Rule: "closed." + path.taskID, Pointer: "/taskId"}, {Rule: "hexcolor|rgb"}}, nil
	})

	for _, want := range []string{
		`{"in":"path","pointer":"/taskId","rule":"app.closed.7"}`, `{"in":"path","pointer":"","rule":"app.invalid"}`,
	} {
		if refused.Response.Status != 400 || !strings.Contains(string(refused.Response.Body), want) {
			t.Errorf("got %d %s, want %s", refused.Response.Status, refused.Response.Body, want)
		}
	}
}

func TestExchange_ApplyRule_LeavesOutAPointerThatIsNone(t *testing.T) {
	log := logged(t)
	loggedPointers = onceLog{}

	for pointer, want := range map[string]string{
		"":                "",
		"/":               "/",
		"/tags/0/a~1b~0c": "/tags/0/a~1b~0c",
		"/é":              "/é",
		"title":           "",
		"/a~b":            "",
		"/a~":             "",
		"/a\xff":          "",
	} {
		outcome := applyTo(newBoundary(t, `{}`), func(context.Context, taskPath) ([]Violation, error) {
			return []Violation{{Rule: "closed", Pointer: pointer}}, nil
		})

		wanted := `{"in":"path","pointer":"` + want + `","rule":"app.closed"}`
		if outcome.Response.Status != 400 || !strings.Contains(string(outcome.Response.Body), wanted) {
			t.Errorf("%q: got %d %s, want %s", pointer, outcome.Response.Status, outcome.Response.Body, wanted)
		}
	}

	assertLogged(t, log, "level=WARN", "no JSON Pointer", "rule=closed")

	if lines := strings.Count(log.String(), "\n"); lines != 1 {
		t.Errorf("got %d lines for one rule, want 1", lines)
	}
}

func TestExchange_ApplyRule_AnErrorIsUnexpected(t *testing.T) {
	declared := &nilableError{code: "tasks.locked"}
	served := newBoundary(t, `{}`)

	outcome := applyTo(served, func(context.Context, taskPath) ([]Violation, error) {
		return []Violation{{Rule: "closed"}}, declared
	})

	served.assertInternalError(t, outcome, 1)

	if !errors.Is(served.reports[0].err, declared) || !strings.HasPrefix(served.reports[0].err.Error(), "an app input rule") {
		t.Errorf("got the report %v", served.reports[0].err)
	}
}

func TestExchange_ApplyRule_StopsAtTheIssuesOfAReply(t *testing.T) {
	served := newBoundary(t, `{}`)

	outcome := applyTo(served, func(context.Context, taskPath) ([]Violation, error) {
		return make([]Violation, 2*maxReportedIssues), nil
	})

	if count := strings.Count(string(outcome.Response.Body), unnamedAppRule); count != maxReportedIssues {
		t.Errorf("got %d issues, want %d", count, maxReportedIssues)
	}
}

func TestRuleOnTheWire(t *testing.T) {
	x := &Exchange{context: t.Context, api: &API{ID: "names"}, operation: &Operation{ID: "names"}}

	for name, want := range map[string]string{
		"a":                                    "app.a",
		"ownerEmail_2.x-y":                     "app.ownerEmail_2.x-y",
		strings.Repeat("a", 64):                "app." + strings.Repeat("a", 64),
		strings.Repeat("a", 65):                unnamedAppRule,
		"":                                     unnamedAppRule,
		"1a":                                   unnamedAppRule,
		"a\n":                                  unnamedAppRule,
		"hexcolor|rgb":                         unnamedAppRule,
		strings.Repeat("é", 40):                unnamedAppRule,
		"a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11": unnamedAppRule,
	} {
		if got := x.ruleOnTheWire(name); got != want {
			t.Errorf("%q is written %q, want %q", name, got, want)
		}
	}

	if shown := shownRule("a" + strings.Repeat("é", 40)); shown != "a"+strings.Repeat("é", 31) {
		t.Errorf("got %q, want whole characters", shown)
	}
}

func TestOnceLog_LogsEachRuleOnce(t *testing.T) {
	t.Parallel()

	var (
		log    onceLog
		firsts atomic.Int64
		group  sync.WaitGroup
	)

	for range 8 {
		group.Go(func() {
			for position := range 2 * maxLoggedOnce {
				if log.isFirst(loggedPlace{rule: strings.Repeat("a", position)}) {
					firsts.Add(1)
				}
			}
		})
	}

	group.Wait()

	if got := firsts.Load(); got != maxLoggedOnce {
		t.Errorf("logged %d rules, want %d", got, maxLoggedOnce)
	}
}

func TestOptional_ValidatorValue(t *testing.T) {
	t.Parallel()

	for _, none := range []Optional[string]{{}, Null[string]()} {
		if pointer, isPointer := none.ValidatorValue().(*string); !isPointer || pointer != nil {
			t.Errorf("%v: got %v, want a nil pointer of its type", none, pointer)
		}
	}

	text := Some("a")

	pointer, isPointer := text.ValidatorValue().(*string)
	if !isPointer || pointer == nil || *pointer != "a" {
		t.Fatalf("got %v, want a pointer to the value", pointer)
	}

	*pointer = "b"

	if value, _ := text.Get(); value != "a" {
		t.Error("the pointer changes the value")
	}
}
