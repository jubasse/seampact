package seampact

import (
	"math"
	"strings"
	"testing"
)

func TestVersionETag(t *testing.T) {
	var absent *int64

	for _, test := range []struct {
		name    string
		version any
		want    string
	}{
		{"an integer", int64(7), `"7"`},
		{"a negative integer", int64(-1), `"-1"`},
		{"a whole double", 7.0, `"7"`},
		{"a visible text", "a!~", `"a!~"`},
		{"an empty text", "", `""`},
		{"a present optional", Some("v1"), `"v1"`},
		{"a pointer", new(int64(7)), `"7"`},
		{"the largest safe integer", int64(maxSafeInteger), `"9007199254740991"`},
		{"the smallest safe integer", int64(-maxSafeInteger), `"-9007199254740991"`},
		{"an integer past the safe ones", int64(maxSafeInteger + 1), ""},
		{"an integer below the safe ones", int64(-maxSafeInteger - 1), ""},
		{"a fraction", 1.5, ""},
		{"no number", math.NaN(), ""},
		{"a space", "a b", ""},
		{"a quote", `a"b`, ""},
		{"an accent", "caf\u00e9", ""},
		{"a line of its own", "a\r\nb", ""},
		{"a delete character", "a\x7f", ""},
		{"null", absent, ""},
		{"a null optional", Null[string](), ""},
		{"a boolean", true, ""},
		{"a list", []int64{7}, ""},
	} {
		t.Run(test.name, func(t *testing.T) {
			tag, err := VersionETag("revision", test.version)

			if tag != test.want || (err == nil) != (test.want != "") {
				t.Errorf("got %q and the error %v, want %q", tag, err, test.want)
			}

			if err != nil && !strings.Contains(err.Error(), `"revision"`) {
				t.Errorf("the error %q does not name the member", err)
			}
		})
	}
}

// linkTo gives the successor link of a request of /v1/tasks/{taskId}/legacy.
func linkTo(t *testing.T, sentID, successor string) (link string, err error) {
	t.Helper()

	served := newBoundary(t, `{}`)
	served.operation.Request.Template = "/v1/tasks/{taskId}/legacy"
	served.request.ReceivedPath = "/v1/tasks/" + sentID + "/legacy"

	outcome := served.serve(func(x *Exchange) (StoredResponse, error) {
		link, err = x.SuccessorLink(successor, "successor-version")

		return answerOK(x)
	})

	if outcome.Response.Status != 200 {
		t.Fatalf("the request is answered %d %s", outcome.Response.Status, outcome.Response.Body)
	}

	return link, err
}

func TestExchange_SuccessorLink(t *testing.T) {
	for _, test := range []struct{ sentID, successor, want string }{
		{"7", "/v2/tasks/{taskId}", "/v2/tasks/7"},
		{"007", "/v2/tasks/{taskId}", "/v2/tasks/007"},
		{"a%2Fb%3E%3B", "/v2/tasks/{taskId}", "/v2/tasks/a%2Fb%3E%3B"},
		{"%7e-._", "/v2/tasks/{taskId}", "/v2/tasks/~-._"},
		{"caf%c3%a9", "/v2/tasks/{taskId}", "/v2/tasks/caf%C3%A9"},
		{"50%", "/v2/tasks/{taskId}", "/v2/tasks/50%25"},
		{"a+b%20c", "/v2/tasks/{taskId}", "/v2/tasks/a%2Bb%20c"},
		{"7", "/v2/tasks/{taskId}:archive/{taskId}", "/v2/tasks/7:archive/7"},
		{"7", "/v2/tasks", "/v2/tasks"},
	} {
		t.Run(test.sentID+" to "+test.successor, func(t *testing.T) {
			link, err := linkTo(t, test.sentID, test.successor)
			if err != nil {
				t.Fatalf("the link is refused: %v", err)
			}

			if want := "<" + test.want + `>; rel="successor-version"`; link != want {
				t.Errorf("got %q, want %q", link, want)
			}
		})
	}
}

func TestExchange_SuccessorLink_RefusesAParameterOfItsOwn(t *testing.T) {
	link, err := linkTo(t, "7", "/v2/{otherId}")

	if link != "" || err == nil || !strings.Contains(err.Error(), `"otherId"`) {
		t.Errorf("got %q and the error %v, want an error that names otherId", link, err)
	}
}
