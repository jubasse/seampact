package familytest_test

import (
	"encoding/json/v2"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/presences/schemas"
	tasks "github.com/jubasse/seampact/go/familytest/generated/tasks/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

const (
	requiredMembers = `"requiredText":"a","optionalText":"","nullableText":"","eitherText":"",` +
		`"requiredCount":9007199254740993,"optionalCount":0,"nullableCount":0,"eitherCount":0,` +
		`"requiredRatio":0.5,"optionalRatio":0,"nullableRatio":0,"eitherRatio":0,` +
		`"requiredFlag":true,"optionalFlag":false,"nullableFlag":false,"eitherFlag":false,` +
		`"requiredTime":"2026-01-02T03:04:05.006Z","optionalTime":"0001-01-01T00:00:00Z",` +
		`"nullableTime":"0001-01-01T00:00:00Z","eitherTime":"0001-01-01T00:00:00Z",` +
		`"requiredLevel":"2","optionalLevel":"high","nullableLevel":"in_progress","eitherLevel":"x_id",` +
		`"requiredLabels":["a"],"optionalLabels":[],"nullableLabels":[],"eitherLabels":[],` +
		`"requiredItem":{"id":"1"},"optionalItem":{"id":""},"nullableItem":{"id":""},"eitherItem":{"id":""},` +
		`"requiredPayload":{"a":[1.0]},"optionalPayload":null,"nullablePayload":0,"eitherPayload":""`

	nullMembers = `"requiredText":"","nullableText":null,"eitherText":null,` +
		`"requiredCount":0,"nullableCount":null,"eitherCount":null,` +
		`"requiredRatio":0,"nullableRatio":null,"eitherRatio":null,` +
		`"requiredFlag":false,"nullableFlag":null,"eitherFlag":null,` +
		`"requiredTime":"0001-01-01T00:00:00Z","nullableTime":null,"eitherTime":null,` +
		`"requiredLevel":"2","nullableLevel":null,"eitherLevel":null,` +
		`"requiredLabels":[],"nullableLabels":null,"eitherLabels":null,` +
		`"requiredItem":{"id":""},"nullableItem":null,"eitherItem":null,` +
		`"requiredPayload":null,"nullablePayload":null,"eitherPayload":null`

	absentMembers = `"requiredText":"","nullableText":null,"requiredCount":0,"nullableCount":null,` +
		`"requiredRatio":0,"nullableRatio":null,"requiredFlag":false,"nullableFlag":null,` +
		`"requiredTime":"0001-01-01T00:00:00Z","nullableTime":null,"requiredLevel":"2","nullableLevel":null,` +
		`"requiredLabels":[],"nullableLabels":null,"requiredItem":{"id":""},"nullableItem":null,` +
		`"requiredPayload":null,"nullablePayload":null`
)

func written(t *testing.T, value any) string {
	t.Helper()

	encoded, err := json.Marshal(value)
	if err != nil {
		t.Fatalf("write a %T: %v", value, err)
	}

	return string(encoded)
}

// readBack reads the JSON as a T, then writes it.
func readBack[T any](t *testing.T, text string) string {
	t.Helper()

	var value T
	if err := json.Unmarshal([]byte(text), &value, json.RejectUnknownMembers(true)); err != nil {
		t.Fatalf("read %s: %v", text, err)
	}

	return written(t, value)
}

func TestSchemas_KeepTheirJSON(t *testing.T) {
	for name, test := range map[string]struct {
		text     string
		readBack func(*testing.T, string) string
	}{
		"every value":  {"{" + requiredMembers + "}", readBack[schemas.Presences]},
		"every null":   {"{" + nullMembers + "}", readBack[schemas.Presences]},
		"every absent": {"{" + absentMembers + "}", readBack[schemas.Presences]},
		"lists": {
			`{"texts":["a",null],"rows":[[1],[]],"holes":[null,[],["a"]],"items":[null,{"id":"1"}],"payloads":[null,1,{}]}`,
			readBack[schemas.Lists],
		},
		"names": {
			`{"error":"1","$ref":"2","a b.c":"3","été-404":"4","404":"5","task_id":"6"}`,
			readBack[schemas.Names],
		},
		"a folder in folders": {
			`{"name":"a","parent":{"name":"b","parent":null,"children":[],"next":null},` +
				`"children":[{"name":"c","children":[],"next":null}],` +
				`"cover":{"folder":{"name":"d","children":[],"next":null}},"next":null}`,
			readBack[schemas.Folder],
		},
		"every form": {
			`{"type":"a","firstName":"b","lastName":null,"nickname":null,"aliases":[null,"c"],"payload":null}`,
			readBack[tasks.Presence],
		},
	} {
		t.Run(name, func(t *testing.T) {
			if got := test.readBack(t, test.text); got != test.text {
				t.Errorf("got  %s\nwant %s", got, test.text)
			}
		})
	}
}

func TestSchemas_WriteTheTagOfAVariant(t *testing.T) {
	item := schemas.ChoiceItemVariant{Value: schemas.Item{ID: "1"}}
	nothing := schemas.ChoiceNothingAtAllVariant{}

	for want, value := range map[string]any{
		`{"id":"1"}`: item.Value,
		`{"requiredChoice":{"kind":"item","id":"1"},"nullableChoice":null,"list":[{"kind":"nothing.at_all"},null]}`: schemas.Choices{
			RequiredChoice: item,
			List:           []schemas.Choice{nothing, nil},
		},
		`{"requiredChoice":{"kind":"item","id":"1"},"optionalChoice":{"kind":"nothing.at_all"},` +
			`"nullableChoice":{"kind":"item","id":"1"},"eitherChoice":null,"list":[]}`: schemas.Choices{
			RequiredChoice: &item,
			OptionalChoice: nothing,
			NullableChoice: item,
			EitherChoice:   seampact.Null[schemas.Choice](),
		},
		`{"kind":"folder.moved","folder":{"children":[]}}`: tasks.NoticeFolderMovedVariant{},
	} {
		if got := written(t, value); got != want {
			t.Errorf("got  %s\nwant %s", got, want)
		}
	}
}
