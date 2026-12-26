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

// BenchmarkDecode reads the bodies and queries that cost the most for their size, before any authentication. A body of
// 1.5 ("fractions") is the measure of the others.
func BenchmarkDecode(b *testing.B) {
	emptyMember := gzipped(b, "")
	contract := RequestContract{
		Template: "/",
		Query:    []Parameter{{Name: "sort", List: CommaList}},
		Body:     &BodyContract{Media: "application/json", LimitBytes: costLimitBytes},
	}

	cases := []struct {
		name, coding, body, query string
		refusal                   error
	}{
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

	for _, test := range cases {
		b.Run(test.name, func(b *testing.B) {
			b.ReportAllocs()

			for b.Loop() {
				header := jsonHeader()
				if test.coding != "" {
					header.Set("Content-Encoding", test.coding)
				}

				request := Request{EscapedPath: "/", RawQuery: test.query, Header: header, Body: strings.NewReader(test.body)}

				decoded, err := contract.decode(request)
				if !errors.Is(err, test.refusal) {
					b.Fatalf("got %v, want %v", err, test.refusal)
				}

				requestFingerprint("POST", "/", decoded, nil)
			}
		})
	}
}
