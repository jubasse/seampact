package seampact

import (
	"context"
	"log/slog"
	"regexp"
	"unicode/utf8"
)

// Violation is what an app's own input rule refuses in the part of the request it reads.
type Violation struct {
	// Rule is the rule's name, written app.<rule> on the wire: a letter, then up to 63 letters, digits, '_', '.' or '-'.
	Rule string
	// Pointer is the JSON Pointer of the value inside that part, by its names on the wire, as /tags/0, empty for the whole of
	// it. The issue goes out without a text that is no JSON Pointer, and the log says so.
	Pointer string
}

const (
	appRulePrefix  = "app."
	unnamedAppRule = appRulePrefix + "invalid"
	maxShownRule   = 64
)

var (
	usableRule  = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9_.-]{0,63}$`)
	jsonPointer = regexp.MustCompile(`^(?:/(?:[^~/]|~[01])*)*$`)
	// loggedRules and loggedPointers are the rules already logged for their name and for a pointer.
	loggedRules, loggedPointers onceLog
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

		issues.add(Issue{In: in, Pointer: x.pointerOnTheWire(violation), Rule: x.ruleOnTheWire(violation.Rule)})
	}

	return nil
}

func (x *Exchange) ruleOnTheWire(name string) string {
	// The shape of a UUID is a library's own code, not a name the app gave.
	if usableRule.MatchString(name) && !uuidText.MatchString(name) {
		return appRulePrefix + name
	}

	shown := shownRule(name)

	if loggedRules.isFirst(loggedPlace{api: x.api.ID, operation: x.operation.ID, rule: shown}) {
		writeLog(x.Context(), slog.LevelWarn, "seampact: an app input rule has no usable name, so its issue is "+unnamedAppRule+
			"; name it with a letter, then up to 63 letters, digits, '_', '.' or '-', and not with a UUID",
			"api", x.api.ID, "operation", x.operation.ID, "rule", shown)
	}

	return unnamedAppRule
}

// pointerOnTheWire is empty for a text that is no JSON Pointer. The log names the rule only: a pointer may hold what the
// client sent.
func (x *Exchange) pointerOnTheWire(violation Violation) string {
	if utf8.ValidString(violation.Pointer) && jsonPointer.MatchString(violation.Pointer) {
		return violation.Pointer
	}

	shown := shownRule(violation.Rule)

	if loggedPointers.isFirst(loggedPlace{api: x.api.ID, operation: x.operation.ID, rule: shown}) {
		writeLog(x.Context(), slog.LevelWarn, "seampact: an app input rule gave a text that is no JSON Pointer, so its issue has none"+
			"; start each step with '/', and write '~' as ~0 and '/' as ~1 inside a name",
			"api", x.api.ID, "operation", x.operation.ID, "rule", shown)
	}

	return ""
}

func shownRule(name string) string {
	end := min(len(name), maxShownRule)
	for end < len(name) && end > 0 && !utf8.RuneStart(name[end]) {
		end--
	}

	return name[:end]
}
