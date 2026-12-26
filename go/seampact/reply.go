package seampact

import (
	"fmt"
	"log/slog"
	"net/http"
)

// Reply is what a generated result gives the boundary to encode. For generated code.
type Reply struct {
	Status int
	Header http.Header
	Body   any
}

// StoredResponse is an encoded reply, as an idempotency store keeps it. It prints its status only, since its header
// and body may hold personal data.
type StoredResponse struct {
	Status int
	Header http.Header
	Body   []byte
}

// Format writes the status only, whatever the verb.
func (r StoredResponse) Format(state fmt.State, _ rune) {
	_, _ = fmt.Fprintf(state, "{%d %s}", r.Status, redactedText)
}

// LogValue shows the status only.
func (r StoredResponse) LogValue() slog.Value { return slog.GroupValue(slog.Int("status", r.Status)) }
