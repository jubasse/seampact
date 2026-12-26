package seampact

import (
	"fmt"
	"io"
	"log/slog"
)

const redactedText = "[redacted]"

// redacted hides from fmt and slog the struct that embeds it: a request may hold credentials.
type redacted struct{}

// Format writes no value, whatever the verb.
func (redacted) Format(state fmt.State, _ rune) { writeText(state, redactedText) }

// LogValue shows no value to slog.
func (redacted) LogValue() slog.Value { return slog.StringValue(redactedText) }

func writeText(state fmt.State, text string) {
	// A formatter has nowhere to report a failed write: fmt gives its own error to the caller.
	_, _ = io.WriteString(state, text)
}
