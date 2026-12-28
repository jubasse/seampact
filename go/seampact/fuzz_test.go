package seampact

import (
	"errors"
	"net/http"
	"slices"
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
			ReceivedPath: path,
			RawQuery:     query,
			Header:       jsonHeader("X-Tags", field, "X-Attempt", field, "Content-Encoding", coding),
			Body:         strings.NewReader(body),
		})
		if err != nil {
			assertKnownRefusal(t, err)
			return
		}

		// Whatever was read is valid JSON once written, and reads back as itself: every digest rests on it.
		input := jsonValue{kind: kindArray, items: []jsonValue{decoded.path, decoded.query, decoded.headers}}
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

// FuzzServe reads all of a request, credentials included, and answers its body back.
func FuzzServe(f *testing.F) {
	f.Add("/tasks/a%20b", "sort=a,b&x=%C3%A9", "a,b", "Bearer t", "session=s", "identity", `{"a":[1e2,"\ud83d\ude00",null]}`)
	f.Add("/tasks/%FF", "&=&a&a", "caf\xe9", "bearer", `session="s"; session=2`, "gzip", gzipped(f, `[-0.0,1e300,true]`))
	f.Add("/tasks/%2F", "a[]=1", "", "", "session=", "", `{"10":1,"9":{"~/":"2026-12-26T09:00:00Z"}}`)

	api, operation := wholeInput("/tasks/{taskId}", &BodyContract{Media: "application/json", LimitBytes: 1 << 12, KeepRaw: true})
	identity := IdentityContract{
		ID: "user", PrincipalSchema: "UserPrincipal", CSRFHeader: "X-CSRF",
		Sources: []CredentialSource{
			{Scheme: "bearer", Place: CredentialInBearer},
			{Scheme: "session", Place: CredentialInCookie, Name: "session"},
		},
	}

	f.Fuzz(func(t *testing.T, path, query, field, authorization, cookie, coding, body string) {
		request := Request{
			Method:           http.MethodPut,
			ReceivedPath:     path,
			RawQuery:         query,
			Header:           jsonHeader("X-Tags", field, "X-CSRF", field, "Authorization", authorization, "Cookie", cookie, "Content-Encoding", coding),
			ReportUnexpected: func(err error, failure Failure) { t.Errorf("reported %v\n%s", err, failure.Stack) },
		}

		for _, read := range []func(at Cursor){readAsSent, readChecked} {
			request.Body = strings.NewReader(body)

			var sent *jsonValue

			steps := wholeInputSteps(read)
			outcome := Serve(t.Context, api, operation, request, func(x *Exchange) (StoredResponse, error) {
				sent = x.decoded.body

				if _, err := x.RequiredCredentials(identity); err != nil {
					return StoredResponse{}, err
				}

				return steps(x)
			})

			assertWholeReply(t, outcome, sent)
		}
	})
}

func assertWholeReply(t *testing.T, outcome Outcome, sent *jsonValue) {
	t.Helper()

	reply := outcome.Response

	if outcome.Abort || !slices.Contains([]int{200, 204, 304, 400, 401, 403, 404, 413, 415}, reply.Status) {
		t.Fatalf("the reply is %d %s", reply.Status, reply.Body)
	}

	if len(reply.Body) == 0 {
		return
	}

	answered, err := decodeJSON(reply.Body)
	if err != nil {
		t.Fatalf("the reply %s is not read back: %v", reply.Body, err)
	}

	if reply.Status == http.StatusOK && canonical(answered) != canonical(*sent) {
		t.Errorf("the reply is %s, want %s", canonical(answered), canonical(*sent))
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
