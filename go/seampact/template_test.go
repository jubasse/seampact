package seampact

import (
	"fmt"
	"strings"
	"testing"
)

func slotsOf(t testing.TB, object string) []member {
	t.Helper()

	value, err := decodeJSON([]byte(object))
	if err != nil {
		t.Fatal(err)
	}

	return value.members
}

func slotMember(name string) TemplateMember {
	return TemplateMember{Name: TemplateText(name), Value: TemplateSlot{Slot: name}}
}

// noValue is what a template without a value is written as here.
const noValue = "no value"

func rendered(template Template, scope templateScope) string {
	value, hasValue := template.render(scope)
	if !hasValue {
		return noValue
	}

	return string(appendJSON(nil, value))
}

func TestTemplate(t *testing.T) {
	data := TemplateObject{Members: []TemplateMember{slotMember("data"), slotMember("meta")}}
	nested := TemplateObject{Members: []TemplateMember{
		{Name: TemplateText("source"), Value: TemplateObject{Members: []TemplateMember{slotMember("pointer")}}},
		slotMember("code"),
	}}
	merging := TemplateObject{Members: []TemplateMember{slotMember("code"), slotMember("status")}, Merge: "params"}
	twice := TemplateObject{Members: []TemplateMember{
		slotMember("code"),
		{Name: TemplateSlot{Slot: "name"}, Value: TemplateBool(true)},
	}}
	joined := TemplateJoin{
		TemplateText("/tasks/"),
		TemplateSlot{Slot: "task", Members: []string{"id"}},
		TemplateText("?late="),
		TemplateSlot{Slot: "late"},
	}
	each := TemplateEach{Of: "issues", Item: TemplateObject{Members: []TemplateMember{
		{Name: TemplateSlot{Slot: "item", Members: []string{"in"}}, Value: TemplateSlot{Slot: "item", Members: []string{"pointer"}}},
		slotMember("status"),
	}}}
	group := TemplateGroup{
		Of:   "issues",
		By:   TemplateJoin{TemplateSlot{Slot: "item", Members: []string{"pointer"}}},
		Item: TemplateSlot{Slot: "item", Members: []string{"rule"}},
	}
	fixed := TemplateList{
		TemplateText("v1"),
		TemplateNull{},
		TemplateBool(false), TemplateBool(true), TemplateNumber("-3"),
		TemplateNumber("0.50"),
		TemplateSlot{Slot: "absent"},
	}

	for _, test := range []struct {
		name       string
		template   Template
		slots      string
		absentNull bool
		want       string
	}{
		{name: "an absent member is left out", template: data, slots: `{"data":[1.50]}`, want: `{"data":[1.50]}`},
		{name: "an absent member is null", template: data, slots: `{"data":[1]}`, absentNull: true, want: `{"data":[1],"meta":null}`},
		{name: "null is a value", template: data, slots: `{"data":null}`, want: `{"data":null}`},
		{name: "an object without a member", template: nested, slots: `{"code":"x"}`, want: `{"code":"x"}`},
		{name: "no member at all", template: nested, slots: `{}`, want: noValue},
		{
			name: "merged members win in place", template: merging,
			slots: `{"code":"a","status":409,"params":{"extra":1,"status":2,"more":{"b":1,"a":2}}}`,
			want:  `{"code":"a","status":2,"extra":1,"more":{"b":1,"a":2}}`,
		},
		{name: "nothing to merge", template: merging, slots: `{"code":"a","params":[1]}`, want: `{"code":"a"}`},
		{name: "merged members alone", template: merging, slots: `{"params":{"a":1}}`, want: `{"a":1}`},
		{name: "a name twice", template: twice, slots: `{"code":"a","name":"code"}`, want: `{"code":true}`},
		{name: "a name without a value", template: twice, slots: `{"code":"a","name":null}`, want: `{"code":"a"}`},
		{name: "a joined text", template: joined, slots: `{"task":{"id":7.0},"late":true}`, want: `"/tasks/7?late=true"`},
		{name: "a part is absent", template: joined, slots: `{"task":{},"late":true}`, want: noValue},
		{name: "a part is null", template: joined, slots: `{"task":{"id":null},"late":true}`, want: noValue},
		{name: "a part is a list", template: joined, slots: `{"task":{"id":[7]},"late":true}`, want: noValue},
		{name: "a slot leads nowhere", template: joined, slots: `{"late":true}`, want: noValue},
		{name: "a slot leads through a text", template: joined, slots: `{"task":"id","late":true}`, want: noValue},
		{
			name: "each element", template: each,
			slots: `{"status":400,"issues":[{"in":"body","pointer":"/a"},{"in":"query","pointer":"/b"}]}`,
			want:  `[{"body":"/a","status":400},{"query":"/b","status":400}]`,
		},
		{name: "each of an empty list", template: each, slots: `{"issues":[]}`, want: `[]`},
		{name: "each of a text", template: each, slots: `{"issues":"text"}`, want: noValue},
		{name: "each of an absent slot", template: each, slots: `{}`, want: noValue},
		{
			name: "groups", template: group,
			slots: `{"issues":[{"pointer":"/b","rule":"minLength"},{"rule":"lost"},{"pointer":"/b","rule":"pattern"},{"pointer":"/0","rule":"type"},{"pointer":"/c"}]}`,
			want:  `{"/b":["minLength","pattern"],"/0":["type"]}`,
		},
		{name: "groups of an empty list", template: group, slots: `{"issues":[]}`, want: `{}`},
		{name: "groups of an absent slot", template: group, slots: `{}`, want: noValue},
		{name: "fixed values", template: fixed, slots: `{}`, absentNull: true, want: `["v1",null,false,true,-3,0.50]`},
		{name: "the item slot outside of a list", template: TemplateSlot{Slot: "item"}, slots: `{}`, want: noValue},
	} {
		t.Run(test.name, func(t *testing.T) {
			scope := templateScope{slots: slotsOf(t, test.slots), absentNull: test.absentNull}

			if got := rendered(test.template, scope); got != test.want {
				t.Errorf("got %s, want %s", got, test.want)
			}
		})
	}
}

func TestTemplate_LeavesTheSlotsAsTheyAre(t *testing.T) {
	const slots = `{"code":"a","params":{"code":"b","extra":1}}`

	scope := templateScope{slots: slotsOf(t, slots)}
	template := TemplateObject{Members: []TemplateMember{slotMember("code")}, Merge: "params"}

	for range 2 {
		if got := rendered(template, scope); got != `{"code":"b","extra":1}` {
			t.Errorf("got %s", got)
		}
	}

	if got := string(appendJSON(nil, jsonValue{kind: kindObject, members: scope.slots})); got != slots {
		t.Errorf("the slots became %s", got)
	}
}

func TestRenderBody_IsAnEmptyObjectWithoutAValue(t *testing.T) {
	if got := string(appendJSON(nil, renderBody(TemplateSlot{Slot: "absent"}, templateScope{}))); got != `{}` {
		t.Errorf("got %s, want {}", got)
	}
}

// BenchmarkTemplate renders a payload that fills a generous reply: the cost has to follow its size.
func BenchmarkTemplate(b *testing.B) {
	group := TemplateGroup{Of: "rows", By: TemplateJoin{TemplateSlot{Slot: "item"}}, Item: TemplateSlot{Slot: "item"}}
	merge := TemplateObject{Members: []TemplateMember{slotMember("code")}, Merge: "rows"}

	numbers := make([]string, 100_000)
	for position := range numbers {
		numbers[position] = fmt.Sprintf(`"%d"`, position)
	}

	for name, test := range map[string]struct {
		template Template
		rows     string
	}{
		"groups": {template: group, rows: "[" + strings.Join(numbers, ",") + "]"},
		"merge":  {template: merge, rows: "{" + strings.Join(numbers, ":0,") + ":0}"},
	} {
		b.Run(name, func(b *testing.B) {
			scope := templateScope{slots: slotsOf(b, `{"rows":`+test.rows+`}`)}

			for b.Loop() {
				renderBody(test.template, scope)
			}
		})
	}
}
