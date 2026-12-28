package seampact

import (
	"errors"
	"fmt"
	"strings"
	"testing"
)

// costLimitBytes is a generous body limit: each reader is measured on a body that fills it.
const costLimitBytes = 1 << 20

func repeated(item string) string {
	count := (costLimitBytes - 1) / (len(item) + 1)

	return "[" + strings.Repeat(item+",", count-1) + item + "]"
}

// distinctMembers is one object whose names differ by their end only.
func distinctMembers() string {
	const memberLength = len(`"name_1000000":0,`)

	members := make([]string, costLimitBytes/memberLength-1)
	for position := range members {
		members[position] = fmt.Sprintf(`"name_%d":0`, 1_000_000+position*7919%len(members))
	}

	return "{" + strings.Join(members, ",") + "}"
}

// costlyInput is a request that costs much for its size.
type costlyInput struct {
	name, coding, body, query string
	refusal                   error
}

func (i costlyInput) request() Request {
	header := jsonHeader()
	if i.coding != "" {
		header.Set("Content-Encoding", i.coding)
	}

	return Request{ReceivedPath: "/", RawQuery: i.query, Header: header, Body: strings.NewReader(i.body)}
}

func costlyInputs(b *testing.B) []costlyInput {
	b.Helper()

	emptyMember := gzipped(b, "")

	return []costlyInput{
		{name: "fractions", body: repeated("1.5")},
		{name: "large doubles", body: repeated("1e300")},
		{name: "largest doubles", body: repeated("1.7e308")},
		{name: "large doubles in gzip", coding: "gzip", body: gzipped(b, repeated("1e300"))},
		{name: "digits", body: repeated("0")},
		{name: "one long number", body: "0." + strings.Repeat("1", costLimitBytes-2)},
		{name: "empty objects", body: repeated("{}")},
		{name: "small objects", body: repeated(`{"a":0}`)},
		{name: "members of one object", body: distinctMembers()},
		{name: "nested lists", body: repeated(strings.Repeat("[", 500) + strings.Repeat("]", 500))},
		{name: "escapes", body: `"` + strings.Repeat(`\u0000`, costLimitBytes/6-1) + `"`},
		{name: "empty gzip members", coding: "gzip", body: strings.Repeat(emptyMember, costLimitBytes/len(emptyMember)), refusal: errTooManyMembers},
		{name: "query members", query: strings.Repeat("a&", costLimitBytes/2)},
		{name: "query list", query: "sort=" + strings.Repeat(",", costLimitBytes)},
		{name: "query escapes", query: "a=" + strings.Repeat("%FF", costLimitBytes/3)},
	}
}

// BenchmarkDecode reads the bodies and queries that cost the most for their size, before any authentication. A body of
// 1.5 ("fractions") is the measure of the others.
func BenchmarkDecode(b *testing.B) {
	contract := RequestContract{
		Template: "/",
		Query:    []Parameter{{Name: "sort", List: CommaList}},
		Body:     &BodyContract{Media: "application/json", LimitBytes: costLimitBytes},
	}

	for _, input := range costlyInputs(b) {
		b.Run(input.name, func(b *testing.B) {
			b.ReportAllocs()

			for b.Loop() {
				decoded, err := contract.decode(input.request())
				if !errors.Is(err, input.refusal) {
					b.Fatalf("got %v, want %v", err, input.refusal)
				}

				requestFingerprint("POST", "/", decoded, nil)
			}
		})
	}
}

// BenchmarkServe serves the same requests whole: read as sent and answered back, then checked by rules they break.
func BenchmarkServe(b *testing.B) {
	api, operation := wholeInput("/", &BodyContract{Media: "application/json", LimitBytes: costLimitBytes})
	repeatedText := []costlyInput{
		{name: "texts", body: repeated(`"a"`)},
		{name: "one long text", body: `"` + strings.Repeat("a", costLimitBytes-2) + `"`},
		{name: "one long name", body: `{"` + strings.Repeat("~", costLimitBytes/2) + `":` + repeated("0")[:costLimitBytes/2-9] + `0]}`},
	}

	for _, input := range append(costlyInputs(b), repeatedText...) {
		for mode, read := range map[string]func(at Cursor){"as sent": readAsSent, "checked": readChecked} {
			b.Run(input.name+"/"+mode, func(b *testing.B) {
				b.ReportAllocs()

				var outcome Outcome

				for b.Loop() {
					request := input.request()
					request.ReportUnexpected = func(err error, _ Failure) { b.Fatalf("reported %v", err) }

					outcome = Serve(b.Context, api, operation, request, wholeInputSteps(read))
				}

				b.ReportMetric(float64(len(outcome.Response.Body)), "reply-B")
				b.ReportMetric(float64(outcome.Response.Status), "status")
			})
		}
	}
}

// BenchmarkItems gives a cursor to each item of a list.
func BenchmarkItems(b *testing.B) {
	list := bodyCursor(b, repeated("0"), &Issues{})

	b.ReportAllocs()

	for b.Loop() {
		list.Items()
	}
}
