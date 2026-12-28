package seampact

import (
	"math"
	"net/http"
	"strings"
	"testing"
)

type taskPayload struct {
	ID   int64  `json:"id"`
	Note string `json:"note,omitzero"`
}

var enveloped = ResponseContract{
	Status: 200,
	Media:  "application/json",
	Envelope: TemplateObject{Members: []TemplateMember{
		{Name: TemplateText("data"), Value: TemplateSlot{Slot: "payload"}},
		slotMember("status"),
		slotMember("path"),
		slotMember("meta"),
	}},
}

func TestResponseContract_Reply(t *testing.T) {
	withNull := enveloped
	withNull.AbsentNull = true

	json := http.Header{"Content-Type": {"application/json"}}
	bare := ResponseContract{Status: 201, Media: "application/json"}

	for _, test := range []struct {
		name     string
		contract ResponseContract
		result   Reply
		header   http.Header
		body     string
	}{
		{
			name: "the payload alone", contract: bare,
			result: Reply{Header: http.Header{"Location": {"/v1/tasks/7"}}, Body: taskPayload{ID: math.MaxInt64}},
			header: http.Header{"Content-Type": {"application/json"}, "Location": {"/v1/tasks/7"}},
			body:   `{"id":9223372036854775807}`,
		},
		{
			name: "an envelope", contract: enveloped, result: Reply{Body: taskPayload{ID: 7}}, header: json,
			body: `{"data":{"id":7},"status":200,"path":"/v1/tasks/%37"}`,
		},
		{
			name: "an envelope that writes null", contract: withNull, result: Reply{}, header: json,
			body: `{"data":null,"status":200,"path":"/v1/tasks/%37","meta":null}`,
		},
		{
			name: "no body", contract: ResponseContract{Status: 204, ETag: true},
			result: Reply{Header: http.Header{"x-several": {"a\tb", "é", ""}}},
			header: http.Header{"X-Several": {"a\tb", "é", ""}},
		},
	} {
		t.Run(test.name, func(t *testing.T) {
			reply, err := test.contract.reply(test.result, Request{ReceivedPath: "/v1/tasks/%37"})
			if err != nil {
				t.Fatal(err)
			}

			assertReply(t, reply, test.contract.Status, test.header, test.body)
		})
	}
}

func TestResponseContract_RefusesWhatItCannotSend(t *testing.T) {
	bare := ResponseContract{Status: 200, Media: "application/json"}

	for name, test := range map[string]struct {
		contract ResponseContract
		result   Reply
		want     string
	}{
		"a payload that is not JSON":    {bare, Reply{Body: math.NaN()}, "float64"},
		"the same in an envelope":       {enveloped, Reply{Body: math.NaN()}, "float64"},
		"a body the status cannot have": {ResponseContract{Status: 204}, Reply{Body: taskPayload{}}, "204"},
	} {
		if _, err := test.contract.reply(test.result, Request{}); err == nil || !strings.Contains(err.Error(), test.want) {
			t.Errorf("%s: got the error %v, want one that names %s", name, err, test.want)
		}
	}

	for _, value := range []string{"secret\r\nSet-Cookie: b", "secret\nb", "secret\x00", "secret\x7f"} {
		_, err := bare.reply(Reply{Header: http.Header{"Etag": {"fine"}, "Location": {"/", value}}}, Request{})
		if err == nil || !strings.Contains(err.Error(), "Location") || strings.Contains(err.Error(), "secret") {
			t.Errorf("%q: got the error %v, want one that names the header only", value, err)
		}
	}
}

func TestResponseContract_AnswersIfNoneMatch(t *testing.T) {
	contract := ResponseContract{
		Status: 200, Media: "application/json", ETag: true, SuccessHeaders: []string{"deprecation"},
	}
	computed := strongETag([]byte(`{"id":7}`))

	for _, test := range []struct {
		name, own, want string
		ifNoneMatch     []string
		isKnown         bool
	}{
		{name: "no condition", want: computed},
		{name: "the same tag", want: computed, ifNoneMatch: []string{computed}, isKnown: true},
		{name: "a weak tag in a list", want: computed, ifNoneMatch: []string{`"a" , W/` + computed}, isKnown: true},
		{name: "a second header", want: computed, ifNoneMatch: []string{`"a"`, computed}, isKnown: true},
		{name: "any tag", want: computed, ifNoneMatch: []string{"*"}, isKnown: true},
		{name: "another tag", want: computed, ifNoneMatch: []string{`"a"`, "", computed + "x"}},
		{name: "the handler's tag", own: `"v7"`, want: `"v7"`, ifNoneMatch: []string{`"v7"`}, isKnown: true},
		{name: "the body's tag beside the handler's", own: `"v7"`, want: `"v7"`, ifNoneMatch: []string{computed}},
	} {
		t.Run(test.name, func(t *testing.T) {
			answered := http.Header{"Cache-Control": {"private"}, "Deprecation": {"@1"}}
			if test.own != "" {
				answered["ETag"] = []string{test.own}
			}

			request := Request{Header: http.Header{"If-None-Match": test.ifNoneMatch}}

			reply, err := contract.reply(Reply{Header: answered, Body: taskPayload{ID: 7}}, request)
			if err != nil {
				t.Fatal(err)
			}

			if test.isKnown {
				assertReply(t, reply, 304, http.Header{"Cache-Control": {"private"}, "Etag": {test.want}}, "")

				return
			}

			assertReply(t, reply, 200, http.Header{
				"Cache-Control": {"private"}, "Content-Type": {"application/json"}, "Deprecation": {"@1"}, "Etag": {test.want},
			}, `{"id":7}`)

			if len(answered["Content-Type"]) != 0 {
				t.Error("the handler's own header was changed")
			}
		})
	}
}
