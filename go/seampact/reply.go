package seampact

import (
	"fmt"
	"log/slog"
	"maps"
	"net/http"
	"slices"
	"strings"
)

const (
	varyHeader = "Vary"
	// everyHeader in Vary says that the reply varies on more than headers, so no name beside it means anything.
	everyHeader = "*"
)

// Reply is what a generated result gives the boundary to encode. For generated code.
type Reply struct {
	Status int
	Header http.Header
	Body   any
}

// MergeReplyHeader writes the headers of a reply over those already on a response, each replacing the one of its name.
// Vary is the exception: the names of the reply join those the app's middleware set, as CORS and compression do. For
// adapters.
func MergeReplyHeader(response, reply http.Header) {
	added := reply.Values(varyHeader)
	current := response.Values(varyHeader)

	maps.Copy(response, reply)

	if len(added) > 0 {
		response.Set(varyHeader, mergedVary(slices.Concat(current, added)))
	}
}

// mergedVary lists each name of the Vary values once, whatever its case, in the order they come.
func mergedVary(values []string) string {
	var names []string

	for _, value := range values {
		for name := range strings.SplitSeq(value, ",") {
			name = strings.TrimSpace(name)
			isKnown := slices.ContainsFunc(names, func(known string) bool { return strings.EqualFold(known, name) })

			switch {
			case name == everyHeader:
				return everyHeader
			case name != "" && !isKnown:
				names = append(names, name)
			}
		}
	}

	return strings.Join(names, ", ")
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
