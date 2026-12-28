package seampact

import (
	"maps"
	"net/http"
	"slices"
	"testing"
)

// problemFormat merges the parameters into the body.
var problemFormat = &ErrorFormat{
	Media: "application/problem+json",
	Body: TemplateObject{
		Members: []TemplateMember{slotMember("title"), slotMember("status"), slotMember("code"), slotMember("nature")},
		Merge:   "params",
	},
}

// envelopeFormat keeps the parameters apart and writes what is missing.
var envelopeFormat = &ErrorFormat{
	Media: "application/json",
	Body: TemplateObject{Members: []TemplateMember{{
		Name:  TemplateText("error"),
		Value: TemplateObject{Members: []TemplateMember{slotMember("code"), slotMember("title"), slotMember("params")}},
	}}},
	AbsentNull: true,
}

func assertReply(t *testing.T, got StoredResponse, status int, header http.Header, body string) {
	t.Helper()

	if got.Status != status || string(got.Body) != body {
		t.Errorf("got %d %s, want %d %s", got.Status, got.Body, status, body)
	}

	if !maps.EqualFunc(got.Header, header, slices.Equal) {
		t.Errorf("got the header %v, want %v", got.Header, header)
	}
}

func dataOf(t *testing.T, params string) errorData {
	t.Helper()

	value, err := decodeJSON([]byte(params))
	if err != nil {
		t.Fatal(err)
	}

	return errorData{params: &value}
}

func TestErrorFormat_Reply(t *testing.T) {
	t.Run("merged parameters", func(t *testing.T) {
		locked := &ErrorContract{Code: "tasks.locked", Status: 409, Nature: "refused", Title: "Locked", Sensitive: true}

		assertReply(t, problemFormat.reply(locked, dataOf(t, `{"lockedBy":"u_1"}`)), 409,
			http.Header{"Content-Type": {"application/problem+json"}, "Cache-Control": {"no-store"}},
			`{"title":"Locked","status":409,"code":"tasks.locked","nature":"refused","lockedBy":"u_1"}`)
	})

	t.Run("absent members", func(t *testing.T) {
		notFound := &ErrorContract{Code: "api.notFound", Status: 404, Nature: "refused"}

		assertReply(t, problemFormat.reply(notFound, errorData{}), 404,
			http.Header{"Content-Type": {"application/problem+json"}},
			`{"status":404,"code":"api.notFound","nature":"refused"}`)
		assertReply(t, envelopeFormat.reply(notFound, errorData{}), 404,
			http.Header{"Content-Type": {"application/json"}},
			`{"error":{"code":"api.notFound","title":null,"params":null}}`)
	})
}

func TestErrorFormat_RepeatsTheDelay(t *testing.T) {
	inSeconds := &DelayHeader{Name: "X-Wait", Parameter: "waitMs", Unit: DelayInSeconds}
	inMilliseconds := &DelayHeader{Name: "X-Wait", Parameter: "waitMs", Unit: DelayInMilliseconds}

	for _, test := range []struct {
		header       *DelayHeader
		params       string
		retryAfterMs int64
		want         string
	}{
		{header: inSeconds, params: `{"waitMs":1500}`, want: "2"},
		{header: inSeconds, params: `{"waitMs":2000}`, want: "2"},
		{header: inMilliseconds, params: `{"waitMs":1500}`, want: "1500"},
		{header: inMilliseconds, params: `{"waitMs":1e21}`, want: "1e+21"},
		{header: inSeconds, params: `{"waitMs":1e300}`, want: "1e+297"},
		{header: inSeconds, params: `{"waitMs":0}`, retryAfterMs: 9000, want: "0"},
		{header: inSeconds, params: `{"waitMs":-0.0}`, want: "0"},
		{header: inMilliseconds, params: `{"waitMs":-0.0}`, want: "0"},
		{header: inSeconds, params: `{"waitMs":-1}`},
		{header: inSeconds, params: `{"waitMs":"1500"}`},
		{header: inSeconds, params: `{}`},
		{header: inSeconds, params: `null`},
		{header: inSeconds, params: `{}`, retryAfterMs: 1, want: "1"},
		{header: inSeconds, params: `{}`, retryAfterMs: -1},
	} {
		data := dataOf(t, test.params)
		data.retryAfterMs = test.retryAfterMs

		limited := &ErrorContract{Code: "api.limited", Status: 429, DelayHeader: test.header}
		reply := problemFormat.reply(limited, data)

		if got := reply.Header.Get("X-Wait"); got != test.want || reply.Header.Get("Retry-After") != "" {
			t.Errorf("%s beside %d ms: got the header %v, want %q", test.params, test.retryAfterMs, reply.Header, test.want)
		}
	}
}

func TestErrorFormat_AnnouncesTheAppsDelayWithoutADeclaredHeader(t *testing.T) {
	limited := &ErrorContract{Code: "api.limited", Status: 429}

	if got := problemFormat.reply(limited, errorData{retryAfterMs: 1500}).Header.Get("Retry-After"); got != "2" {
		t.Errorf("got Retry-After %q, want 2", got)
	}

	if got := problemFormat.reply(limited, dataOf(t, `{"":5}`)).Header; len(got) != 1 {
		t.Errorf("got the header %v, want the media type only", got)
	}
}
