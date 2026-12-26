package seampact

import (
	"context"
	"log/slog"
	"regexp"
	"sync"
	"unicode/utf8"
)

// Violation is what an app's own input rule refuses in the part of the request it reads.
type Violation struct {
	// Rule is the rule's name, written app.<rule> on the wire: a letter, then up to 63 letters, digits, '_', '.' or '-'.
	Rule string
	// Pointer is the JSON Pointer of the value inside that part, by its names on the wire, empty for the whole of it.
	Pointer string
}

const (
	appRulePrefix  = "app."
	unnamedAppRule = appRulePrefix + "invalid"
	maxShownRule   = 64
	// maxLoggedRules bounds the memory of an app that builds its names at run time.
	maxLoggedRules = 100
)

var (
	usableRule = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9_.-]{0,63}$`)
	// loggedRules are those already logged for their name.
	loggedRules ruleLog
)

// ApplyRule gives a part of a valid input to the app's rule, nil for none, and adds what it refuses to the issues. Its
// error is an unexpected one. For generated code, which passes a copy: a rule only refuses.
func ApplyRule[Input any](
	x *Exchange, issues *Issues, in RequestPart, rule func(ctx context.Context, input Input) ([]Violation, error), input Input,
) error {
	if rule == nil {
		return nil
	}

	violations, err := rule(x.Context(), input)
	if err != nil {
		return &appCallError{"an app input rule", err}
	}

	for _, violation := range violations {
		// Before the name: a rule may refuse far more than a reply reports.
		if issues.isFull() {
			return nil
		}

		issues.add(Issue{In: in, Pointer: violation.Pointer, Rule: x.ruleOnTheWire(violation.Rule)})
	}

	return nil
}

func (x *Exchange) ruleOnTheWire(name string) string {
	// The shape of a UUID is a library's own code, not a name the app gave.
	if usableRule.MatchString(name) && !uuidText.MatchString(name) {
		return appRulePrefix + name
	}

	shown := shownRule(name)

	if loggedRules.isFirst(loggedRule{api: x.api.ID, operation: x.operation.ID, name: shown}) {
		slog.WarnContext(x.Context(), "seampact: an app input rule has no usable name, so its issue is "+unnamedAppRule+
			"; name it with a letter, then up to 63 letters, digits, '_', '.' or '-', and not with a UUID",
			"api", x.api.ID, "operation", x.operation.ID, "rule", shown)
	}

	return unnamedAppRule
}

func shownRule(name string) string {
	end := min(len(name), maxShownRule)
	for end < len(name) && end > 0 && !utf8.RuneStart(name[end]) {
		end--
	}

	return name[:end]
}

type loggedRule struct{ api, operation, name string }

// ruleLog remembers what is logged, so that a request does not write a line each time.
type ruleLog struct {
	mutex sync.Mutex
	seen  map[loggedRule]struct{}
}

func (l *ruleLog) isFirst(rule loggedRule) bool {
	l.mutex.Lock()
	defer l.mutex.Unlock()

	if _, isSeen := l.seen[rule]; isSeen || len(l.seen) >= maxLoggedRules {
		return false
	}

	if l.seen == nil {
		l.seen = map[loggedRule]struct{}{}
	}

	l.seen[rule] = struct{}{}

	return true
}
