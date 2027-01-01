package seampact

import (
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"math"
	"net/http"
	"slices"
	"strings"
	"testing"
)

// restrictedSchema is the schema the pointers of the tests start at.
const restrictedSchema = "Task"

var jsonReply = ResponseContract{Status: 200, Media: "application/json"}

func restrictedTask(t *testing.T, payload any) *RestrictedBody {
	t.Helper()

	body, err := NewRestrictedBody(restrictedSchema, payload)
	if err != nil {
		t.Fatal(err)
	}

	return body
}

func restrictedTable(t *testing.T, payload any) *RestrictedBody {
	t.Helper()

	table, err := NewRestrictedTable(restrictedSchema, payload)
	if err != nil {
		t.Fatal(err)
	}

	return table
}

// settleEach denies the member at the pointer in the objects whose id is denied, and returns the ids asked for. An
// object without an id is not asked for.
func settleEach(t *testing.T, body *RestrictedBody, pointer string, denied ...string) []string {
	t.Helper()

	var asked []string

	for _, holder := range body.Holders(restrictedSchema, pointer) {
		id, hasID := body.Subject(holder, "id")
		if !hasID {
			body.Hide(holder)

			continue
		}

		if err := body.Settle(holder, decideEffort(slices.Contains(denied, id))); err != nil {
			t.Fatal(err)
		}

		asked = append(asked, id)
	}

	return asked
}

func decideEffort(isDenied bool) error {
	if isDenied {
		return Decide(Undecided, lockedError{code: "tasks.locked"}, "tasks.locked")
	}

	return Decide(Allow, nil, "tasks.locked")
}

func sentBody(t *testing.T, body *RestrictedBody) string {
	t.Helper()

	reply, err := jsonReply.reply(Reply{Body: body}, Request{})
	if err != nil {
		t.Fatal(err)
	}

	return string(reply.Body)
}

func TestRestrictedBody(t *testing.T) {
	for _, test := range []struct {
		name, payload, pointer string
		denied                 []string
		want                   string
		asked                  []string
	}{
		{
			name:    "an allowed member stays",
			payload: `{"title":"Tea","id":"a","effort":3}`, pointer: "/effort",
			want: `{"title":"Tea","id":"a","effort":3}`, asked: []string{"a"},
		},
		{
			name:    "a denied member is absent, and the others stay in their order",
			payload: `{"title":"Tea","id":"a","effort":3,"nested":{"effort":4}}`, pointer: "/effort", denied: []string{"a"},
			want: `{"title":"Tea","id":"a","nested":{"effort":4}}`, asked: []string{"a"},
		},
		{
			name:    "an object without the member is not asked for",
			payload: `{"id":"a","title":"Tea"}`, pointer: "/effort", denied: []string{"a"},
			want: `{"id":"a","title":"Tea"}`,
		},
		{
			name:    "null is a value",
			payload: `{"id":"a","effort":null}`, pointer: "/effort", denied: []string{"a"},
			want: `{"id":"a"}`, asked: []string{"a"},
		},
		{name: "null has no member", payload: `null`, pointer: "/effort", want: `null`},
		{name: "a text has no member", payload: `"effort"`, pointer: "/effort", want: `"effort"`},
		{name: "an empty list has no member", payload: `[]`, pointer: "/effort", want: `[]`},
		{
			name:    "each item of a list",
			payload: `[{"id":"a","effort":1},{"id":"b","effort":2},{"id":"c"}]`, pointer: "/effort", denied: []string{"b"},
			want: `[{"id":"a","effort":1},{"id":"b"},{"id":"c"}]`, asked: []string{"a", "b"},
		},
		{
			name:    "a list of lists",
			payload: `[[{"id":"a","effort":1}],[{"id":"b","effort":2}]]`, pointer: "/effort", denied: []string{"b"},
			want: `[[{"id":"a","effort":1}],[{"id":"b"}]]`, asked: []string{"a", "b"},
		},
		{
			name:    "a list of maps",
			payload: `[{"x":{"id":"a","effort":1},"y":{"id":"b","effort":2}}]`, pointer: "/*/effort", denied: []string{"a"},
			want: `[{"x":{"id":"a"},"y":{"id":"b","effort":2}}]`, asked: []string{"a", "b"},
		},
		{
			name:    "a nested list",
			payload: `{"items":[{"id":"a","effort":1},{"id":"b","effort":2}],"effort":9}`, pointer: "/items/*/effort", denied: []string{"b"},
			want: `{"items":[{"id":"a","effort":1},{"id":"b"}],"effort":9}`, asked: []string{"a", "b"},
		},
		{
			name:    "a nested list of lists",
			payload: `{"rows":[[{"id":"a","effort":1},{"id":"b","effort":2}]]}`, pointer: "/rows/*/*/effort", denied: []string{"b"},
			want: `{"rows":[[{"id":"a","effort":1},{"id":"b"}]]}`, asked: []string{"a", "b"},
		},
		{
			name:    "the items of a deep list, whose holders share their first steps",
			payload: `{"a":{"b":{"c":[{"id":"a","effort":1},{"id":"b","effort":2},{"id":"c","effort":3}]}}}`,
			pointer: "/a/b/c/*/effort", denied: []string{"a", "b"},
			want: `{"a":{"b":{"c":[{"id":"a"},{"id":"b"},{"id":"c","effort":3}]}}}`, asked: []string{"a", "b", "c"},
		},
		{
			name:    "a nested list no segment stands for",
			payload: `{"items":[{"id":"a","effort":1}]}`, pointer: "/items/effort", denied: []string{"a"},
			want: `{"items":[{"id":"a"}]}`, asked: []string{"a"},
		},
		{
			name:    "a map, whose keys are escaped nowhere",
			payload: `{"x/y~":{"id":"a","effort":1},"z":{"id":"b","effort":2}}`, pointer: "/*/effort", denied: []string{"a", "b"},
			want: `{"x/y~":{"id":"a"},"z":{"id":"b"}}`, asked: []string{"a", "b"},
		},
		{
			name:    "a last star is the name of a member",
			payload: `{"in/out~":{"id":"a","*":1,"~1":2}}`, pointer: "/in~1out~0/*", denied: []string{"a"},
			want: `{"in/out~":{"id":"a","~1":2}}`, asked: []string{"a"},
		},
		{
			name:    "an object without the member named star is not asked for",
			payload: `[{"id":"a","*":1},{"id":"b"}]`, pointer: "/*", denied: []string{"a"},
			want: `[{"id":"a"},{"id":"b"}]`, asked: []string{"a"},
		},
		{
			name:    "an escaped tilde before a digit",
			payload: `{"in/out~":{"id":"a","*":1,"~1":2}}`, pointer: "/in~1out~0/~01", denied: []string{"a"},
			want: `{"in/out~":{"id":"a","*":1}}`, asked: []string{"a"},
		},
		{
			name:    "an object without a text id is not asked for, and its member is absent",
			payload: `[{"effort":1},{"id":null,"effort":2},{"id":7,"effort":3}]`, pointer: "/effort",
			want: `[{},{"id":null},{"id":7}]`,
		},
	} {
		t.Run(test.name, func(t *testing.T) {
			body := restrictedTask(t, json.RawMessage(test.payload))
			asked := settleEach(t, body, test.pointer, test.denied...)

			if got := sentBody(t, body); got != test.want {
				t.Errorf("sent %s, want %s", got, test.want)
			}

			if !slices.Equal(asked, test.asked) {
				t.Errorf("asked for %q, want %q", asked, test.asked)
			}
		})
	}
}

func TestRestrictedBody_Table(t *testing.T) {
	table := restrictedTable(t, json.RawMessage(
		`{"effort":{"id":"a","effort":1},"list":[{"id":"b","effort":2},{"id":"c","effort":3}],"x/y~":{"id":"d","effort":4}}`,
	))

	asked := settleEach(t, table, "/effort", "b", "d")

	const want = `{"effort":{"id":"a","effort":1},"list":[{"id":"b"},{"id":"c","effort":3}],"x/y~":{"id":"d"}}`
	if got := sentBody(t, table); got != want {
		t.Errorf("sent %s, want %s", got, want)
	}

	if !slices.Equal(asked, []string{"a", "b", "c", "d"}) {
		t.Errorf("asked for %q", asked)
	}
}

func TestRestrictedBody_OfAnotherSchemaHasNoHolder(t *testing.T) {
	task := json.RawMessage(`{"id":"a","effort":1}`)

	for name, body := range map[string]*RestrictedBody{
		"a value": restrictedTask(t, task), "a table": restrictedTable(t, map[string]any{"a": task}),
	} {
		if holders := body.Holders("Summary", "/effort"); len(holders) != 0 {
			t.Errorf("%s: %d holders, want none", name, len(holders))
		}
	}
}

// TestRestrictedBody_SeveralRights finds the holders of both rights first: removing one member moves those after it.
func TestRestrictedBody_SeveralRights(t *testing.T) {
	body := restrictedTask(t, json.RawMessage(
		`{"cost":1,"id":"a","owner":{"id":"b","phone":"1","mail":"m"},"rows":[{"id":"c","phone":"2"},{"id":"d","phone":"3"}]}`,
	))

	costs := body.Holders(restrictedSchema, "/cost")
	phones := slices.Concat(body.Holders(restrictedSchema, "/owner/phone"), body.Holders(restrictedSchema, "/rows/*/phone"))

	for _, holder := range slices.Concat(costs, phones) {
		body.Hide(holder)
	}

	if got, want := sentBody(t, body), `{"id":"a","owner":{"id":"b","mail":"m"},"rows":[{"id":"c"},{"id":"d"}]}`; got != want {
		t.Errorf("sent %s, want %s", got, want)
	}
}

func TestRestrictedBody_WithoutItsHolder(t *testing.T) {
	body := restrictedTask(t, json.RawMessage(`{"owner":{"id":"b","phone":"1"}}`))
	phones := body.Holders(restrictedSchema, "/owner/phone")

	for _, owner := range body.Holders(restrictedSchema, "/owner") {
		body.Hide(owner)
	}

	for _, phone := range phones {
		if id, hasID := body.Subject(phone, "id"); hasID {
			t.Errorf("a removed object still has the id %q", id)
		}

		body.Hide(phone)
	}

	if got := sentBody(t, body); got != `{}` {
		t.Errorf("sent %s, want {}", got)
	}
}

func TestRestrictedBody_Settle(t *testing.T) {
	gone := errors.New("the rights are gone")
	denied := lockedError{code: "tasks.locked"}

	for _, test := range []struct {
		name     string
		decided  error
		isFailed bool
		want     string
	}{
		{"allowed", Decide(Allow, nil), false, `{"effort":1}`},
		{"denied", Decide(Undecided, denied, "tasks.locked"), false, `{}`},
		{"denied with its pointer", DecideField("/effort", Undecided, denied, "tasks.locked"), false, `{}`},
		{"a failure", Decide(Undecided, gone, "tasks.locked"), true, `{}`},
		{"a failure with its pointer", DecideField("/effort", Undecided, gone, "tasks.locked"), true, `{}`},
		{"a denial with a code of another right", Decide(Undecided, denied, "tasks.hidden"), true, `{}`},
		{"no answer", Decide(Undecided, nil, "tasks.locked"), true, `{}`},
		{"two answers", Decide(Allow, denied, "tasks.locked"), true, `{}`},
	} {
		t.Run(test.name, func(t *testing.T) {
			body := restrictedTask(t, json.RawMessage(`{"effort":1}`))

			for _, holder := range body.Holders(restrictedSchema, "/effort") {
				if err := body.Settle(holder, test.decided); (err != nil) != test.isFailed || err != nil && !errors.Is(err, test.decided) {
					t.Errorf("got the error %v, want the decision's: %t", err, test.isFailed)
				}
			}

			if got := sentBody(t, body); got != test.want {
				t.Errorf("sent %s, want %s", got, test.want)
			}
		})
	}
}

type effortPayload struct {
	ID     string           `json:"id"`
	Count  int64            `json:"count"`
	Price  json.Number      `json:"price"`
	Ratio  float64          `json:"ratio"`
	Labels map[string]int64 `json:"labels"`
	Note   string           `json:"note"`
	Effort *int64           `json:"effort"`
}

// TestRestrictedBody_KeepsTheBytes compares with the encoder alone: a caller with every right gets the same entity tag.
func TestRestrictedBody_KeepsTheBytes(t *testing.T) {
	payload := effortPayload{
		ID: "a", Count: math.MaxInt64, Price: "1234567890.12345678901234567890", Ratio: 1e21,
		Labels: map[string]int64{"z": 1, "é": math.MinInt64, "a": 2},
		Note:   "<é>& \"\\/\b\f\n\r\t\x01\x7f\u2028\U0001f375",
	}

	plain, err := jsonReply.reply(Reply{Body: payload}, Request{})
	if err != nil {
		t.Fatal(err)
	}

	body := restrictedTask(t, payload)
	settleEach(t, body, "/effort")

	if got := sentBody(t, body); got != string(plain.Body) {
		t.Errorf("sent %s, want %s", got, plain.Body)
	}

	settleEach(t, body, "/effort", "a")

	if got, want := sentBody(t, body), strings.Replace(string(plain.Body), `,"effort":null`, "", 1); got != want {
		t.Errorf("sent %s, want %s", got, want)
	}
}

func TestRestrictedBody_LeavesTheAppItsValue(t *testing.T) {
	effort := int64(3)
	payload := map[string]*effortPayload{"x": {ID: "a", Effort: &effort}}

	body := restrictedTable(t, payload)
	settleEach(t, body, "/effort", "a")

	if kept := payload["x"].Effort; kept == nil || *kept != 3 {
		t.Error("the member of the app's own value is gone")
	}

	payload["x"].ID = "changed"

	if got := sentBody(t, body); strings.Contains(got, "changed") || strings.Contains(got, "effort") {
		t.Errorf("sent %s, want the value at the time of the reply, without the effort", got)
	}
}

func TestRestrictedBody_InAReply(t *testing.T) {
	task := json.RawMessage(`{"id":"a","effort":9007199254740993}`)
	projected := strongETag([]byte(`{"id":"a"}`))
	tagged := ResponseContract{Status: 200, Media: "application/json", ETag: true}

	restricted := tagged
	restricted.Restricted = true

	envelopedAndTagged := enveloped
	envelopedAndTagged.ETag = true

	const inEnvelope = `{"data":{"id":"a"},"status":200,"path":"/v1/tasks/%37"}`

	for _, test := range []struct {
		name        string
		contract    ResponseContract
		own         string
		ifNoneMatch string
		status      int
		tag, body   string
	}{
		{"the tag is the one of what is left", restricted, "", "", 200, projected, `{"id":"a"}`},
		{"the tag of the whole body is not known", restricted, "", strongETag(task), 200, projected, `{"id":"a"}`},
		{"the tag of what is left is known", restricted, "", projected, 304, projected, ""},
		{"the tag of a version never answers", restricted, `"1"`, `"1"`, 200, `"1"`, `{"id":"a"}`},
		{"an envelope", envelopedAndTagged, "", "", 200, strongETag([]byte(inEnvelope)), inEnvelope},
	} {
		t.Run(test.name, func(t *testing.T) {
			body := restrictedTask(t, task)
			settleEach(t, body, "/effort", "a")

			request := Request{ReceivedPath: "/v1/tasks/%37", Header: http.Header{"If-None-Match": {test.ifNoneMatch}}}

			result := Reply{Body: body}
			if test.own != "" {
				result.Header = http.Header{"ETag": {test.own}}
			}

			reply, err := test.contract.reply(result, request)
			if err != nil {
				t.Fatal(err)
			}

			header := http.Header{"Etag": {test.tag}}
			if test.status == http.StatusOK {
				header["Content-Type"] = []string{"application/json"}
			}

			assertReply(t, reply, test.status, header, test.body)
		})
	}
}

type unlistedState string

func (unlistedState) MarshalText() ([]byte, error) {
	return nil, errors.New("not a state of the contract")
}

func TestRestrictedBody_RefusesWhatTheEncoderRefuses(t *testing.T) {
	for _, payload := range []any{math.NaN(), map[string]any{"state": unlistedState("lost")}, func() {}} {
		if body, err := NewRestrictedBody(restrictedSchema, payload); err == nil || body != nil {
			t.Errorf("a %T: got the error %v, want the encoder's and no body", payload, err)
		}

		if table, err := NewRestrictedTable(restrictedSchema, payload); err == nil || table != nil {
			t.Errorf("a table of %T: got the error %v, want the encoder's and no body", payload, err)
		}
	}
}

// TestRestrictedBody_InsideAnotherValue: only the body of a reply is written, so nothing leaves beside the rights, and
// an empty object never stands for it.
func TestRestrictedBody_InsideAnotherValue(t *testing.T) {
	body := restrictedTask(t, json.RawMessage(`{"effort":"`+secret+`"}`))

	for _, payload := range []any{*body, []any{body}, map[string]any{"data": body}, []RestrictedBody{*body}} {
		if reply, err := jsonReply.reply(Reply{Body: payload}, Request{}); !errors.Is(err, errMisplacedRestrictedBody) {
			t.Errorf("a %T was sent as %q with the error %v", payload, reply.Body, err)
		}

		if nested, err := NewRestrictedBody(restrictedSchema, payload); !errors.Is(err, errMisplacedRestrictedBody) {
			t.Errorf("a %T made the body %v with the error %v", payload, nested, err)
		}
	}
}

func TestRestrictedBody_PrintsNothing(t *testing.T) {
	body := restrictedTask(t, json.RawMessage(`{"`+secret+`":{"effort":"`+secret+`"}}`))
	holders := body.Holders(restrictedSchema, "/*/effort")

	if len(holders) != 1 {
		t.Fatalf("%d holders, want one", len(holders))
	}

	for _, value := range []any{body, *body, holders, holders[0], &holders[0], Reply{Body: body}} {
		var logged strings.Builder

		slog.New(slog.NewJSONHandler(&logged, nil)).Info("reply", "value", value)
		slog.New(slog.NewTextHandler(&logged, nil)).Info("reply", "value", value)

		for _, verb := range []string{"%v", "%+v", "%#v", "%s", "%q", "%x", "%d"} {
			_, _ = fmt.Fprintf(&logged, verb, value)
		}

		if printed := logged.String(); strings.Contains(printed, secret) || !strings.Contains(printed, redactedText) {
			t.Errorf("a %T prints as %s", value, printed)
		}
	}
}
