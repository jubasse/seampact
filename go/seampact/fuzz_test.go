package seampact

import (
	"errors"
	"net/http"
	"strings"
	"testing"
	"unicode/utf8"
)

func FuzzRequestContract_Decode(f *testing.F) {
	f.Add("/tasks/a%20b", "dryRun=true&x=%C3%A9", "a,b", "identity", `{"a":[1e2,"\ud83d\ude00",null]}`)
	f.Add("/tasks/%zz", "&=&a&a", "caf\xe9", "gzip", gzipped(f, `[-0.0]`)+gzipped(f, " "))
	f.Add("/tasks/%FF", "a=%E2%82", "", "deflate", deflated(f, `{"10":1,"9":2}`))

	contract := updateTask
	contract.Body = &BodyContract{Media: "application/json", LimitBytes: 1 << 12, KeepRaw: true}

	f.Fuzz(func(t *testing.T, path, query, field, coding, body string) {
		decoded, err := contract.decode(Request{
			EscapedPath: path,
			RawQuery:    query,
			Header:      jsonHeader("X-Tags", field, "X-Attempt", field, "Content-Encoding", coding),
			Body:        strings.NewReader(body),
		})
		if err != nil {
			assertKnownRefusal(t, err)
			return
		}

		// Whatever was read is valid JSON once written, and reads back as itself: every digest rests on it.
		input := Value{kind: kindArray, items: []Value{decoded.path, decoded.query, decoded.headers}}
		if decoded.body != nil {
			input.items = append(input.items, *decoded.body)
		}

		text := canonical(input)

		if again, err := decodeJSON([]byte(text)); err != nil || canonical(again) != text {
			t.Errorf("%s does not read back: %v", text, err)
		}

		if fingerprint := requestFingerprint(http.MethodPut, contract.Template, decoded, []string{"x-tags"}); len(fingerprint) != 64 {
			t.Errorf("fingerprint %s", fingerprint)
		}
	})
}

func assertKnownRefusal(t *testing.T, err error) {
	t.Helper()

	_, isMalformed := errors.AsType[*malformedError](err)
	_, isTooLarge := errors.AsType[payloadTooLargeError](err)

	if !isMalformed && !isTooLarge && !errors.Is(err, errUnknownRoute) && !errors.Is(err, errUnsupportedMedia) {
		t.Errorf("an unknown refusal: %v", err)
	}
}

func FuzzRepairedUTF8(f *testing.F) {
	f.Add("a\xe2\x82\xffé")

	f.Fuzz(func(t *testing.T, text string) {
		repaired := repairedUTF8(text)

		if !utf8.ValidString(repaired) || utf8.ValidString(text) && repaired != text {
			t.Errorf("%q is repaired to %q", text, repaired)
		}
	})
}
