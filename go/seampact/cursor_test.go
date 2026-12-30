package seampact

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"
)

func bodyCursor(t testing.TB, body string, issues *Issues) Cursor {
	t.Helper()

	value, err := decodeJSON([]byte(body))
	if err != nil {
		t.Fatal(err)
	}

	return Cursor{value: &value, in: InBody, issues: issues}
}

// brokenRules are the rules a check of one value breaks.
func brokenRules(t *testing.T, body string, check func(Cursor)) []string {
	t.Helper()

	var issues Issues

	check(bodyCursor(t, body, &issues))

	var rules []string

	for _, issue := range issues.list {
		if issue.In != InBody || issue.Pointer != "" {
			t.Errorf("%s: got an issue of the %s at %q, want the whole body", body, issue.In, issue.Pointer)
		}

		rules = append(rules, issue.Rule)
	}

	return rules
}

func TestCursor_Rules(t *testing.T) {
	text := func(checks ...Check[string]) func(Cursor) { return func(c Cursor) { c.Text(checks...) } }
	integer := func(checks ...Check[int64]) func(Cursor) { return func(c Cursor) { c.Integer(checks...) } }
	number := func(checks ...Check[float64]) func(Cursor) { return func(c Cursor) { c.Number(checks...) } }
	state := func(c Cursor) { c.Enum(OneOf("open", "done")) }
	items := func(c Cursor) { c.Items() }
	int64Number := func(c Cursor) { c.Int64() }
	int64Text := func(c Cursor) { c.Int64Text() }
	boolean := func(c Cursor) { c.Boolean() }
	object := func(c Cursor) { c.Object() }
	dateTime := func(c Cursor) { c.DateTime() }
	utc := func(c Cursor) { c.DateTime(MaxLength(20), Pattern(regexp.MustCompile("Z$"))) }

	for _, test := range []struct {
		body  string
		check func(Cursor)
		want  string
	}{
		{`"a"`, text(), ""},
		{`1`, text(MinLength(3)), "type"},
		{`null`, text(), "type"},
		{`"éé"`, text(MinLength(2), MaxLength(2)), ""},
		{`"é"`, text(MinLength(2), Pattern(regexp.MustCompile("^x"))), "minLength pattern"},
		{`"👍👍"`, text(MaxLength(1)), "maxLength"},
		{`"done"`, state, ""},
		{`"Done"`, state, "enum"},
		{`1`, state, "enum"},
		{`null`, state, "enum"},
		{`"0189F8C0-aaaa-7bbb-8ccc-0123456789ab"`, text(UUID()), ""},
		{`"0189f8c0-aaaa-7bbb-8ccc-0123456789ab\n"`, text(UUID()), "format"},
		{`"2024-02-29"`, text(Date()), ""},
		{`"2023-02-29"`, text(Date()), "format"},
		{`"2024-2-9"`, text(Date()), "format"},

		{`1.0`, integer(), ""},
		{`1e2`, integer(Maximum[int64](100), Minimum[int64](100)), ""},
		{`1.5`, integer(), "type"},
		{`"1"`, integer(), "type"},
		{`9007199254740991`, integer(), ""},
		{`9007199254740992`, integer(), "maximum"},
		{`-9007199254740992`, integer(), "minimum"},
		{`1e300`, integer(Maximum[int64](10), MultipleOf[int64]("2")), "maximum maximum"},
		{`-1e300`, integer(Maximum[int64](10), MultipleOf[int64]("2")), "minimum"},
		{`5`, integer(Maximum[int64](4), MultipleOf[int64]("2")), "maximum multipleOf"},
		{`5`, integer(ExclusiveMinimum[int64](5), ExclusiveMaximum[int64](5)), "exclusiveMinimum exclusiveMaximum"},

		{`9223372036854775807`, int64Number, ""},
		{`9223372036854775808`, int64Number, "type"},
		{`"-9223372036854775808"`, int64Text, ""},
		{`"9223372036854775808"`, int64Text, "format"},
		{`"+1"`, int64Text, "format"},
		{`"01"`, int64Text, "format"},
		{`1`, int64Text, "type"},

		{`0.3`, number(MultipleOf[float64]("0.1")), ""},
		{`0.35`, number(MultipleOf[float64]("0.1"), Minimum(0.36)), "multipleOf minimum"},
		{`1e300`, number(MultipleOf[float64]("0.5")), ""},
		{`true`, number(), "type"},

		{`true`, boolean, ""},
		{`0`, boolean, "type"},

		{`[]`, items, ""},
		{`{}`, items, "type"},
		{`[]`, object, "type"},

		{`"2024-05-01t10:00:00.123456789z"`, dateTime, ""},
		{`"2024-05-01T10:00:00+23:59"`, dateTime, ""},
		{`"2024-05-01T10:00:00"`, dateTime, "format"},
		{`"2024-05-01T10:00:00,5Z"`, dateTime, "format"},
		{`"2024-05-01T10:00:00.1234567890Z"`, dateTime, "format"},
		{`"2024-05-01T23:59:60Z"`, dateTime, "format"},
		{`"2024-02-30T10:00:00Z"`, dateTime, "format"},
		{`"2024-05-01T10:00:00+24:00"`, dateTime, "format"},
		{`7`, dateTime, "type"},
		{`"2024-05-01T10:00:00Z"`, utc, ""},
		{`"2024-05-01T10:00:00+01:00"`, utc, "maxLength pattern"},
		{`"nope"`, utc, "format pattern"},
		{`7`, utc, "type"},
	} {
		if got := strings.Join(brokenRules(t, test.body, test.check), " "); got != test.want {
			t.Errorf("%s breaks %q, want %q", test.body, got, test.want)
		}
	}
}

func TestCursor_Values(t *testing.T) {
	var issues Issues

	object, _ := bodyCursor(t, `{
		"text": "a", "yes": true, "whole": 1e2, "big": 9223372036854775807, "digits": "-12", "half": 0.5,
		"at": "2024-05-01t10:00:00.5+02:00", "none": null, "opaque": {"b": 1.50, "a": ["\u2028", false, null]}
	}`, &issues).Object()

	member := func(name string) Cursor {
		found, isPresent := object.Required(name)
		if !isPresent {
			t.Fatalf("no member %q", name)
		}

		return found
	}

	for name, isRight := range map[string]bool{
		"text":   member("text").Text() == "a",
		"yes":    member("yes").Boolean(),
		"whole":  member("whole").Integer() == 100,
		"big":    member("big").Int64() == 9223372036854775807,
		"digits": member("digits").Int64Text() == -12,
		"half":   member("half").Number() == 0.5,
		"at":     member("at").DateTime().Equal(time.Date(2024, 5, 1, 8, 0, 0, 500_000_000, time.UTC)),
		"none":   member("none").IsNull() && !member("text").IsNull(),
		"opaque": string(member("opaque").JSON()) == "{\"b\":1.50,\"a\":[\"\u2028\",false,null]}",
	} {
		if !isRight {
			t.Errorf("the member %q is not read as sent", name)
		}
	}

	if issues.Any() {
		t.Errorf("got the issues %v, want none", issues.list)
	}
}

func TestObjectCursor_Issues(t *testing.T) {
	var issues Issues

	object, _ := bodyCursor(t, `{"tags":["a",1],"x/y~z":0,"open":{"k":true}}`, &issues).Object()
	object.RefuseUnknown("tags", "open", "title")

	if _, isPresent := object.Required("title"); isPresent {
		t.Error("an absent member is present")
	}

	if _, isPresent := object.Optional("effort"); isPresent {
		t.Error("an absent optional member is present")
	}

	object.RefuseMember("kind", "oneOf")

	tags, _ := object.Required("tags")
	for _, tag := range tags.Items() {
		tag.Text()
	}

	open, _ := object.Optional("open")
	entries, _ := open.Object()

	for name, entry := range entries.Members() {
		if name != "k" {
			t.Errorf("got the member %q, want k", name)
		}

		entry.Text()
	}

	want := []issue{
		{InBody, "/x~1y~0z", "unknownKeys"},
		{InBody, "/title", "required"},
		{InBody, "/kind", "oneOf"},
		{InBody, "/tags/1", "type"},
		{InBody, "/open/k", "type"},
	}
	if !slices.Equal(issues.list, want) {
		t.Errorf("got %v, want %v", issues.list, want)
	}
}

func TestIssues_KeepsTheFirstHundred(t *testing.T) {
	var issues Issues

	list := bodyCursor(t, "[0"+strings.Repeat(",0", 149)+"]", &issues)
	for _, item := range list.Items() {
		item.Text()
	}

	if len(issues.list) != 100 || issues.list[99].Pointer != "/99" {
		t.Errorf("got %d issues, want the first 100", len(issues.list))
	}

	if got := len(issues.value().items); got != 100 {
		t.Errorf("a reply reports %d issues, want 100", got)
	}
}

func TestIssues_StopsOnceItsPointersAreLong(t *testing.T) {
	for _, test := range []struct {
		keyBytes, want int
	}{
		{keyBytes: 1_000_000, want: 1},
		{keyBytes: maxPointerBytes/2 - len("/") - len("/0"), want: 2},
		{keyBytes: maxPointerBytes / 200, want: 100},
	} {
		var issues Issues

		body := `{"` + strings.Repeat("k", test.keyBytes) + `":[0` + strings.Repeat(",0", 99) + `]}`
		object, _ := bodyCursor(t, body, &issues).Object()

		for _, list := range object.Members() {
			for _, item := range list.Items() {
				item.Text()
			}
		}

		if got := len(issues.list); got != test.want {
			t.Errorf("a key of %d bytes gives %d issues, want %d", test.keyBytes, got, test.want)
		}

		if reply := appendJSON(nil, issues.value()); len(reply) > len(body)+2*maxPointerBytes {
			t.Errorf("a body of %d bytes is answered %d bytes of issues", len(body), len(reply))
		}
	}
}

func TestMultipleOf_RefusesABadDivisor(t *testing.T) {
	for _, divisor := range []string{"0", "-1", "x", ""} {
		func() {
			defer func() {
				if recover() == nil {
					t.Errorf("MultipleOf(%q) did not panic", divisor)
				}
			}()

			MultipleOf[int64](divisor)
		}()
	}
}

func TestCursor_PrintsNoValue(t *testing.T) {
	var issues Issues

	cursor := bodyCursor(t, `{"password":"hunter2"}`, &issues)
	object, _ := cursor.Object()

	for _, printed := range []string{fmt.Sprintf("%v %+v %#v", cursor, cursor, cursor), fmt.Sprintf("%+v", object)} {
		if strings.Contains(printed, "hunter2") || !strings.Contains(printed, redactedText) {
			t.Errorf("got %s, want no value", printed)
		}
	}
}

func TestCursor_RunsNoCheckOnceTheIssuesAreFull(t *testing.T) {
	t.Parallel()

	runs := 0
	broken := Check[string]{"pattern", func(string) bool {
		runs++

		return false
	}}

	var issues Issues

	text := textValue("a")

	for range 2 * maxReportedIssues {
		Cursor{value: &text, in: InBody, issues: &issues}.Text(broken)
	}

	if runs != maxReportedIssues {
		t.Errorf("the check ran %d times, want %d", runs, maxReportedIssues)
	}
}

func TestCursor_ItemsShareTheirList(t *testing.T) {
	list := bodyCursor(t, "["+strings.Repeat("0,", 999)+"0]", &Issues{})

	// One for the list's own cursor and one for the slice, whatever the length.
	if allocations := testing.AllocsPerRun(10, func() { list.Items() }); allocations > 2 {
		t.Errorf("got %v allocations for 1000 items, want 2", allocations)
	}
}
