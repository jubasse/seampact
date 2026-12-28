package seampact

import (
	"bytes"
	"encoding/json"
	jsonv2 "encoding/json/v2"
	"fmt"
	"log/slog"
	"net/http"
	"strings"
	"testing"
)

const secret = "s3cr3t"

type patch struct {
	Title Optional[string]   `json:"title,omitzero"`
	Tags  Optional[[]string] `json:"tags,omitzero"`
}

func TestOptional(t *testing.T) {
	tests := []struct {
		name            string
		optional        Optional[string]
		isPresent       bool
		isNull, isZero  bool
		printed, logged string
	}{
		{name: "absent", isZero: true, printed: "absent", logged: "absent"},
		{name: "null", optional: Null[string](), isNull: true, printed: "null", logged: "<nil>"},
		{name: "empty value", optional: Some(""), isPresent: true},
		{name: "value", optional: Some("a"), isPresent: true, printed: "a", logged: "a"},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			_, isPresent := test.optional.Get()

			if isPresent != test.isPresent || test.optional.IsNull() != test.isNull || test.optional.IsZero() != test.isZero {
				t.Errorf("present %t, null %t, zero %t", isPresent, test.optional.IsNull(), test.optional.IsZero())
			}

			if printed := fmt.Sprint(test.optional); printed != test.printed {
				t.Errorf("printed %q, want %q", printed, test.printed)
			}

			if logged := test.optional.LogValue().String(); logged != test.logged {
				t.Errorf("logged %q, want %q", logged, test.logged)
			}
		})
	}
}

func TestOptional_JSON(t *testing.T) {
	tests := []struct {
		name  string
		patch patch
		want  string
	}{
		{name: "absent", want: `{}`},
		{name: "null", patch: patch{Title: Null[string](), Tags: Null[[]string]()}, want: `{"title":null,"tags":null}`},
		{name: "values", patch: patch{Title: Some("a"), Tags: Some([]string{"b"})}, want: `{"title":"a","tags":["b"]}`},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			withV1, err := json.Marshal(test.patch)
			if err != nil || string(withV1) != test.want {
				t.Errorf("encoding/json: %s, %v; want %s", withV1, err, test.want)
			}

			withV2, err := jsonv2.Marshal(test.patch)
			if err != nil || string(withV2) != test.want {
				t.Errorf("encoding/json/v2: %s, %v; want %s", withV2, err, test.want)
			}
		})
	}
}

type hidden string

func (hidden) String() string       { return redactedText }
func (hidden) GoString() string     { return redactedText }
func (hidden) LogValue() slog.Value { return slog.StringValue(redactedText) }

func TestNoSecretIsPrinted(t *testing.T) {
	principal := textValue(secret)
	header := http.Header{"Authorization": {secret}}
	contract := RequestContract{Template: "/{id}", Body: &BodyContract{Media: "application/json", LimitBytes: 64, KeepRaw: true}}
	request := Request{
		ReceivedPath: "/" + secret,
		RawQuery:     secret + "=" + secret,
		Header:       http.Header{"Content-Type": {"application/json"}, "X-Key": {secret}},
		Body:         strings.NewReader(`["` + secret + `"]`),
	}

	decoded, err := contract.decode(request)
	if err != nil {
		t.Fatal(err)
	}

	body, err := contract.Body.parse([]byte(`["` + secret + `"]`))
	if err != nil {
		t.Fatal(err)
	}

	reply := StoredResponse{Status: http.StatusCreated, Header: header, Body: []byte(secret)}
	values := map[string]any{
		"value":           principal,
		"value pointer":   &principal,
		"request":         request,
		"decoded request": decoded,
		"decoded body":    body,
		"key parts":       idempotencyKeyParts{principal: &principal, clientKey: secret},
		"stored response": reply,
		"begin":           IdempotencyBegin{State: IdempotencyReplay, Reply: reply},
		"optional":        Some(hidden(secret)),
	}

	for name, value := range values {
		t.Run(name, func(t *testing.T) {
			var log bytes.Buffer

			slog.New(slog.NewTextHandler(&log, nil)).Info("text", "value", value)
			slog.New(slog.NewJSONHandler(&log, nil)).Info("json", "value", value)

			// A struct held by another one is printed through its field, not as an argument.
			holder := struct{ Held any }{Held: value}
			output := fmt.Sprintf("%v %+v %#v %s %q %x %+v", value, value, value, value, value, value, holder) + log.String()

			if strings.Contains(output, secret) || strings.Contains(output, fmt.Sprintf("%x", secret)) {
				t.Errorf("the secret is in %s", output)
			}
		})
	}
}

func TestScopeValue(t *testing.T) {
	scope := ResolvedScope{ID: "c1", Value: 7}

	if number, ok := ScopeValue[int](scope); !ok || number != 7 {
		t.Errorf("got %d, %t", number, ok)
	}

	if text, ok := ScopeValue[string](scope); ok || text != "" {
		t.Errorf("another type gives %q, %t", text, ok)
	}

	if _, ok := ScopeValue[any](ResolvedScope{}); ok {
		t.Error("a scope without a value gives one")
	}
}
