package seampact

import (
	"net/http"
	"testing"
)

func newVersionedBoundary(t *testing.T, name string, isEntityTag bool) *boundary {
	t.Helper()

	served := newIdempotentBoundary(t, "")
	served.operation.VersionHeader = &VersionHeader{Name: name, IsEntityTag: isEntityTag}
	served.operation.Request.Headers = append(served.operation.Request.Headers, Parameter{Name: name})
	served.operation.Idempotency.CountedHeaders = []string{name}
	served.operation.Refusals = append(served.operation.Refusals,
		RefusalContract{Role: RefusalPreconditionRequired, Error: &ErrorContract{Code: "api.versionRequired", Status: 428, Nature: "refused"}},
		RefusalContract{Role: RefusalPreconditionFailed, Error: &ErrorContract{Code: "api.stale", Status: 412, Nature: "refused"}},
	)

	return served
}

func TestExchange_SentVersion(t *testing.T) {
	for _, test := range []struct {
		name   string
		header string
		sent   []string
		want   string
		status int
	}{
		{"no tag", "if-match", nil, "", 428},
		{"an empty tag header", "if-match", []string{" \t"}, "", 428},
		{"any version", "if-match", []string{"*"}, "", 428},
		{"a strong tag", "if-match", []string{` "7" `}, "7", 200},
		{"a weak tag", "if-match", []string{`W/"7"`}, "7", 200},
		{"an empty version", "if-match", []string{`""`}, "", 200},
		{"a version of Latin-1 bytes", "if-match", []string{"\"\xe9\""}, "é", 200},
		{"no quotes", "if-match", []string{"7"}, "", 412},
		{"a weak mark in lower case", "if-match", []string{`w/"7"`}, "", 412},
		{"a list", "if-match", []string{`"7", "8"`}, "", 412},
		{"two headers", "if-match", []string{`"7"`, `"8"`}, "", 412},
		{"a line after the tag", "if-match", []string{"\"7\"\n"}, "", 412},
		{"no header of the app's own", "x-version", nil, "", 428},
		{"an empty header of the app's own", "x-version", []string{""}, "", 428},
		{"a header of the app's own", "x-version", []string{`"7"`}, `"7"`, 200},
		{"a star in a header of the app's own", "x-version", []string{"*"}, "*", 200},
	} {
		t.Run(test.name, func(t *testing.T) {
			served := newVersionedBoundary(t, test.header, test.header == "if-match")

			for _, value := range test.sent {
				served.request.Header.Add(test.header, value)
			}

			var version string

			outcome := served.serve(func(x *Exchange) (StoredResponse, error) {
				var err error
				if version, err = x.SentVersion(); err != nil {
					return StoredResponse{}, err
				}

				return answerOK(x)
			})

			if version != test.want || outcome.Response.Status != test.status || len(served.reports) != 0 {
				t.Errorf("got %q, %d and %v, want %q and %d", version, outcome.Response.Status, served.reports, test.want, test.status)
			}
		})
	}
}

func TestExchange_SentVersion_RefusesABadContract(t *testing.T) {
	for name, breakContract := range map[string]func(operation *Operation){
		"no version header":       func(operation *Operation) { operation.VersionHeader = nil },
		"an undeclared parameter": func(operation *Operation) { operation.Request.Headers = nil },
	} {
		t.Run(name, func(t *testing.T) {
			served := newVersionedBoundary(t, "if-match", true)
			served.request.Header.Set("If-Match", `"7"`)
			breakContract(served.operation)

			outcome := served.serve(func(x *Exchange) (StoredResponse, error) {
				_, err := x.SentVersion()

				return StoredResponse{}, err
			})

			served.assertInternalError(t, outcome, 1)
		})
	}
}

// The checks read the header as sent, and the fingerprint reads what the handler does, as on every server.
func TestExchange_SentVersion_CountsAsOneRequest(t *testing.T) {
	store := &memoryStore{}

	serve := func(tag string) Outcome {
		served := newVersionedBoundary(t, "if-match", true)
		served.request.Header.Set("If-Match", tag)

		return served.serve(func(x *Exchange) (StoredResponse, error) {
			if _, err := x.SentVersion(); err != nil {
				return StoredResponse{}, err
			}

			reply, err := claimed(store, answerOK)(x)

			var issues Issues

			header, _ := x.Headers(&issues).Required("if-match")
			if text := header.Text(); text != tag {
				t.Errorf("the checks read %q, want %q", text, tag)
			}

			return reply, err
		})
	}

	if outcome := serve(`"7"`); outcome.Response.Status != http.StatusOK {
		t.Fatalf("got the status %d", outcome.Response.Status)
	}

	if outcome := serve(`W/"7"`); outcome.Response.Header.Get("Idempotency-Replayed") != "true" {
		t.Errorf("a weak tag of the same version: got %d without a replay", outcome.Response.Status)
	}

	if outcome := serve(`"8"`); outcome.Response.Status != 422 {
		t.Errorf("another version: got %d, want 422", outcome.Response.Status)
	}
}
