package familytest_test

import (
	"context"
	"encoding/json/v2"
	"net/http"
	"slices"
	"strings"
	"testing"

	agreement "github.com/jubasse/seampact/go/familytest/generated/agreement/operations"
	"github.com/jubasse/seampact/go/familytest/generated/agreement/table"
	presences "github.com/jubasse/seampact/go/familytest/generated/presences/operations"
	"github.com/jubasse/seampact/go/familytest/generated/presences/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

// deepestBody is the deepest nesting of arrays and objects a body may have.
const deepestBody = 64

type readIssue struct {
	In      string `json:"in"`
	Pointer string `json:"pointer"`
	Rule    string `json:"rule"`
}

// refusingAPI is an api of one operation, whose refusals carry what the tests read.
func refusingAPI(id, method string, sent seampact.RequestContract) (*seampact.API, *seampact.Operation) {
	refusal := func(role seampact.RefusalRole, status int, params seampact.Template) seampact.RefusalContract {
		return seampact.RefusalContract{
			Role:   role,
			Error:  &seampact.ErrorContract{Code: string(role), Status: status, Nature: "refused"},
			Params: params,
		}
	}
	issues := seampact.TemplateObject{Members: []seampact.TemplateMember{
		{Name: seampact.TemplateText("issues"), Value: seampact.TemplateSlot{Slot: "issues"}},
	}}
	operation := &seampact.Operation{
		ID:          id,
		Method:      method,
		Request:     sent,
		Responses:   []seampact.ResponseContract{{Status: http.StatusOK, Media: "application/json"}},
		ErrorFormat: &seampact.ErrorFormat{Media: "application/json", Body: seampact.TemplateSlot{Slot: "params"}},
		Refusals: []seampact.RefusalContract{
			refusal(seampact.RefusalSchemaInvalid, http.StatusBadRequest, issues),
			refusal(seampact.RefusalPayloadTooLarge, http.StatusRequestEntityTooLarge, nil),
			refusal(seampact.RefusalUnsupportedMediaType, http.StatusUnsupportedMediaType, nil),
		},
	}
	api := &seampact.API{
		ID:            "rows",
		BasePaths:     []string{""},
		ErrorFormat:   operation.ErrorFormat,
		InternalError: &seampact.ErrorContract{Code: "api.internal", Status: http.StatusInternalServerError, Nature: "failed"},
		Operations:    []*seampact.Operation{operation},
	}

	return api, operation
}

// sendBody answers body with the value read from it, or with its issues.
func sendBody[T any](t *testing.T, read func(seampact.Cursor) T, body string) seampact.StoredResponse {
	t.Helper()

	api, operation := refusingAPI("sendRow", http.MethodPut, seampact.RequestContract{
		Template: "/rows",
		Body:     &seampact.BodyContract{Media: "application/json", LimitBytes: 1 << 20},
	})
	request := seampact.Request{
		Method:        http.MethodPut,
		ReceivedPath:  "/rows",
		Header:        http.Header{"Content-Type": {"application/json"}},
		ContentLength: int64(len(body)),
		Body:          strings.NewReader(body),
		ReportUnexpected: func(err error, _ seampact.Failure) {
			t.Errorf("body %s: %v", body, err)
		},
	}

	outcome := seampact.Serve(func() context.Context { return t.Context() }, api, operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) {
			var issues seampact.Issues

			sent, isPresent := x.RequiredBody(&issues)
			if !isPresent {
				return seampact.StoredResponse{}, x.Invalid(&issues)
			}

			value := read(sent)
			if issues.Any() {
				return seampact.StoredResponse{}, x.Invalid(&issues)
			}

			return x.Reply(seampact.Reply{Status: http.StatusOK, Body: value})
		})

	return outcome.Response
}

func expectRead[T any](t *testing.T, read func(seampact.Cursor) T, body string) {
	t.Helper()

	response := sendBody(t, read, body)

	if response.Status != http.StatusOK || string(response.Body) != body {
		t.Errorf("body %s\nanswered %d %s", body, response.Status, response.Body)
	}
}

// expectIssues compares the issues of body with want, each a pointer and a rule.
func expectIssues[T any](t *testing.T, read func(seampact.Cursor) T, body string, want ...[2]string) {
	t.Helper()

	response := sendBody(t, read, body)

	var refused struct {
		Issues []readIssue `json:"issues"`
	}

	if err := json.Unmarshal(response.Body, &refused); err != nil {
		t.Fatalf("body %s answered %d %s: %v", body, response.Status, response.Body, err)
	}

	expected := make([]readIssue, len(want))
	for index, each := range want {
		expected[index] = readIssue{In: "body", Pointer: each[0], Rule: each[1]}
	}

	if response.Status != http.StatusBadRequest || !slices.Equal(refused.Issues, expected) {
		t.Errorf("body %s\nanswered %d %v\nwant %v", body, response.Status, refused.Issues, expected)
	}
}

// The rules, the pointers and the order below are those the Node servers gave for the same bodies.

// The table is the one every server answers alike.
func TestReads_AgreementTable(t *testing.T) {
	for _, row := range table.Rows {
		want := http.StatusBadRequest
		if row.IsAccepted {
			want = http.StatusOK
		}

		if response := sendBody(t, row.Read, row.Body); response.Status != want {
			t.Errorf("row %s, body %s\nanswered %d %s, want %d", row.ID, row.Body, response.Status, response.Body, want)
		}
	}
}

func TestReads_List(t *testing.T) {
	listed := agreement.ReadListed

	expectIssues(t, listed, `{}`, [2]string{"/names", "required"})
	expectIssues(t, listed, `{"names":1}`, [2]string{"/names", "type"})
	expectIssues(t, listed, `{"names":"a"}`, [2]string{"/names", "type"})
	expectIssues(t, listed, `{"names":["ab"]}`, [2]string{"/names", "minItems"})
	expectIssues(t, listed, `{"names":["ab","cd","ef","gh"]}`, [2]string{"/names", "maxItems"})
	expectIssues(t, listed, `{"names":["ab","c"]}`, [2]string{"/names/1", "minLength"})
}

func TestReads_NestedPointers(t *testing.T) {
	listed := agreement.ReadListed

	expectIssues(t, listed, `{"names":["ab","cd"],"id":"nope","code":"A1"}`,
		[2]string{"/id", "format"}, [2]string{"/code", "pattern"})
	expectIssues(t, listed, `{"names":["ab","cd"],"child":{"name":1}}`, [2]string{"/child/name", "type"})
	expectIssues(t, listed, `{"names":["ab","cd"],"children":[{"name":"a"},{}]}`, [2]string{"/children/1/name", "required"})
	expectIssues(t, listed, `{"names":["ab","cd"],"extra":1}`, [2]string{"/extra", "unknownKeys"})
}

func TestReads_Order(t *testing.T) {
	expectIssues(t, agreement.ReadListed, `{"code":"1","zz":1,"names":["a"]}`,
		[2]string{"/names/0", "minLength"}, [2]string{"/names", "minItems"},
		[2]string{"/code", "pattern"}, [2]string{"/zz", "unknownKeys"})
	expectIssues(t, agreement.ReadPoint, `{"left":"x"}`, [2]string{"/left", "type"}, [2]string{"/top", "required"})
}

func TestReads_ScalarRules(t *testing.T) {
	expectIssues(t, agreement.ReadLabelled, `{"label":"abcd"}`, [2]string{"/label", "maxLength"})
	expectIssues(t, agreement.ReadPercent, `{"value":-1}`, [2]string{"/value", "minimum"})
	expectIssues(t, agreement.ReadPercent, `{"value":101}`, [2]string{"/value", "maximum"})
	expectIssues(t, agreement.ReadBounds, `{"aboveZero":0,"belowHundred":100,"step":7}`,
		[2]string{"/aboveZero", "exclusiveMinimum"}, [2]string{"/belowHundred", "exclusiveMaximum"},
		[2]string{"/step", "multipleOf"})
	expectIssues(t, agreement.ReadMember, `{"role":"admin"}`, [2]string{"/role", "enum"})
	expectIssues(t, agreement.ReadMember, `{"role":1}`, [2]string{"/role", "enum"})
	expectIssues(t, agreement.ReadMember, `{"role":null}`, [2]string{"/role", "enum"})
	expectIssues(t, agreement.ReadPoint, `[1]`, [2]string{"", "type"})
}

func TestReads_IntegerPastTheSafeRange(t *testing.T) {
	bounds := agreement.ReadBounds

	expectIssues(t, bounds, `{"step":9007199254740992}`, [2]string{"/step", "maximum"})
	expectIssues(t, bounds, `{"step":-9007199254740992}`, [2]string{"/step", "minimum"})
}

func TestReads_DateTimeRefinements(t *testing.T) {
	edges := agreement.ReadEdges

	expectRead(t, edges, `{"until":"2026-01-01T00:00:00Z"}`)
	expectIssues(t, edges, `{"until":"2026-01-01T00:00:00.5+01:00"}`,
		[2]string{"/until", "maxLength"}, [2]string{"/until", "pattern"})
	expectIssues(t, edges, `{"until":"nope"}`, [2]string{"/until", "format"}, [2]string{"/until", "pattern"})
}

func TestReads_Edges(t *testing.T) {
	edges := agreement.ReadEdges

	expectRead(t, edges, `{"atLeastHalf":1,"atMostLessHalf":-1,"step":0,"grid":[["a"],[]]}`)
	expectRead(t, edges, `{"value":"a","issues":"b","object":"c"}`)
	expectRead(t, edges, `{"owner":"00000000-0000-4000-8000-000000000000","since":"2026-01-01T00:00:00Z"}`)
	expectIssues(t, edges, `{"atLeastHalf":0,"atMostLessHalf":0,"step":5}`,
		[2]string{"/atLeastHalf", "minimum"}, [2]string{"/atMostLessHalf", "maximum"}, [2]string{"/step", "multipleOf"})
	expectIssues(t, edges, `{"grid":[["a"],["b",""]],"value":"","issues":1,"object":""}`,
		[2]string{"/grid/1/1", "minLength"}, [2]string{"/value", "minLength"},
		[2]string{"/issues", "type"}, [2]string{"/object", "minLength"})
	expectIssues(t, edges, `{"isUuid":1,"owner":"nope","since":"nope"}`,
		[2]string{"/isUuid", "type"}, [2]string{"/owner", "format"}, [2]string{"/since", "format"})
}

func TestReads_UnionTag(t *testing.T) {
	notice := agreement.ReadNotice

	expectIssues(t, notice, `{"taskId":"x"}`, [2]string{"/kind", "oneOf"})
	expectIssues(t, notice, `{"kind":"archived"}`, [2]string{"/kind", "oneOf"})
	expectIssues(t, notice, `{"kind":1}`, [2]string{"/kind", "oneOf"})
	expectIssues(t, notice, `[1]`, [2]string{"", "type"})
}

func TestReads_UnionVariants(t *testing.T) {
	expectRead(t, presences.ReadGrid,
		`{"rows":[["high"],[]],"holes":[null,[null,"2"]],"choices":[{"kind":"item","id":"a"},{"kind":"nothing.at_all"}]}`)
	expectRead(t, presences.ReadForest,
		`{"trees":[{"level":"2","branches":[{"kind":"item","id":"a"}],"next":{"level":"2","branches":[],"next":null}}]}`)
	expectIssues(t, presences.ReadChoice, `{"kind":"item","id":1,"extra":1}`,
		[2]string{"/id", "type"}, [2]string{"/extra", "unknownKeys"})
	// The tag is a member of the variant inside its union alone.
	expectIssues(t, presences.ReadItem, `{"kind":"item","id":"a"}`, [2]string{"/kind", "unknownKeys"})

	expectValue := func(read func(seampact.Cursor) schemas.Choice) func(seampact.Cursor) schemas.Choice {
		return func(at seampact.Cursor) schemas.Choice {
			choice := read(at)

			if _, isValue := choice.(schemas.ChoiceItemVariant); !isValue {
				t.Errorf("the variant is a %T", choice)
			}

			return choice
		}
	}

	expectRead(t, expectValue(presences.ReadChoice), `{"kind":"item","id":"a"}`)
}

func TestReads_Presences(t *testing.T) {
	asRequests := strings.NewReplacer(
		// A request holds no integer past 2^53, and an opaque value that may not be null is refused as one.
		"9007199254740993", "9007199254740991",
		`"optionalPayload":null`, `"optionalPayload":[null]`,
		`"requiredPayload":null`, `"requiredPayload":{}`,
	)

	for _, members := range []string{requiredMembers, nullMembers, absentMembers} {
		expectRead(t, presences.ReadPresences, "{"+asRequests.Replace(members)+"}")
	}

	expectRead(t, presences.ReadChoices,
		`{"requiredChoice":{"kind":"item","id":"a"},"nullableChoice":null,"eitherChoice":null,"list":[]}`)
	expectIssues(t, presences.ReadLists, `{"texts":[null],"rows":[null],"holes":[null],"items":[null],"payloads":[null]}`,
		[2]string{"/rows/0", "type"}, [2]string{"/payloads/0", "type"})
	expectIssues(t, presences.ReadChoices, `{"requiredChoice":null,"optionalChoice":null,"nullableChoice":null,"list":null}`,
		[2]string{"/requiredChoice", "type"}, [2]string{"/optionalChoice", "type"}, [2]string{"/list", "type"})
}

func TestReads_DeepestBody(t *testing.T) {
	nested := func(levels int, opening, innermost, closing string) string {
		return strings.Repeat(opening, levels-1) + innermost + strings.Repeat(closing, levels-1)
	}

	expectRead(t, agreement.ReadDeep, nested(deepestBody, `{"next":`, `{}`, `}`))
	expectRead(t, agreement.ReadDeep, nested(deepestBody/2, `{"kids":[`, `{"kids":[]}`, `]}`))

	for _, tag := range []string{"one", "two", "three"} {
		expectRead(t, agreement.ReadDeepNotice, nested(deepestBody, `{"kind":"`+tag+`","next":`, `{"kind":"`+tag+`"}`, `}`))
	}
}
