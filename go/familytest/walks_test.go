package familytest_test

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"reflect"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/familytest/generated/presences/operations"
	"github.com/jubasse/seampact/go/familytest/generated/presences/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

func readPresences(t *testing.T) schemas.Presences {
	t.Helper()

	var presences schemas.Presences
	if err := json.Unmarshal([]byte("{"+requiredMembers+"}"), &presences); err != nil {
		t.Fatalf("read the members: %v", err)
	}

	return presences
}

func nestedFolder() schemas.Folder {
	leaf := schemas.Folder{Name: "leaf", Children: []schemas.Folder{}}
	branch := schemas.Folder{Name: "branch", Children: []schemas.Folder{leaf}, Next: &leaf}

	return schemas.Folder{
		Name:     "root",
		Parent:   seampact.Some(&branch),
		Children: []schemas.Folder{branch, leaf},
		Cover:    seampact.Some(&schemas.File{Folder: branch}),
		Next:     &branch,
	}
}

func nestedChoices() schemas.Choices {
	folder := schemas.ChoiceFolderVariant{Value: nestedFolder()}

	return schemas.Choices{
		RequiredChoice: folder,
		OptionalChoice: folder,
		NullableChoice: folder,
		EitherChoice:   seampact.Some[schemas.Choice](folder),
		List:           []schemas.Choice{folder, schemas.ChoiceItemVariant{}, nil},
	}
}

func nestedRows() schemas.Rows {
	rows := [][]string{{"a", "b"}, {}, nil}

	return schemas.Rows{
		RequiredRows: rows, OptionalRows: rows, NullableRows: &rows, EitherRows: seampact.Some(rows),
	}
}

func nestedLists() schemas.Lists {
	text, hole := "a", []string{"b"}

	return schemas.Lists{
		Texts:    []*string{&text, nil},
		Rows:     [][]int64{{1, 2}, nil},
		Holes:    []*[]string{nil, &hole},
		Items:    []*schemas.Item{{ID: "1"}, nil},
		Payloads: []jsontext.Value{jsontext.Value(`{}`), nil},
	}
}

// sharedMemory names each place under which both values lead to the same bytes.
func sharedMemory(place string, left, right reflect.Value) []string {
	if left.Type() == reflect.TypeFor[time.Time]() {
		return nil
	}

	var shared []string

	switch left.Kind() {
	case reflect.Pointer, reflect.Interface:
		if left.IsNil() {
			return nil
		}

		if left.Kind() == reflect.Pointer && left.Pointer() == right.Pointer() {
			shared = append(shared, place)
		}

		shared = append(shared, sharedMemory(place, left.Elem(), right.Elem())...)
	case reflect.Slice:
		if left.Len() > 0 && left.Pointer() == right.Pointer() {
			shared = append(shared, place)
		}

		for index := range left.Len() {
			item := fmt.Sprintf("%s[%d]", place, index)
			shared = append(shared, sharedMemory(item, left.Index(index), right.Index(index))...)
		}
	case reflect.Struct:
		for index := range left.NumField() {
			field := place + "." + left.Type().Field(index).Name
			shared = append(shared, sharedMemory(field, left.Field(index), right.Field(index))...)
		}
	default:
	}

	return shared
}

func expectClone[T any](t *testing.T, clone func(T) T, value T) {
	t.Helper()

	t.Run(reflect.TypeFor[T]().Name(), func(t *testing.T) {
		copied := clone(value)

		if !reflect.DeepEqual(copied, value) {
			t.Errorf("the copy is %+v, want %+v", copied, value)
		}

		if shared := sharedMemory("value", reflect.ValueOf(value), reflect.ValueOf(copied)); len(shared) > 0 {
			t.Errorf("the copy shares %v", shared)
		}
	})
}

func TestClone_SharesNoMemory(t *testing.T) {
	expectClone(t, operations.ClonePresences, readPresences(t))
	expectClone(t, operations.CloneLists, nestedLists())
	expectClone(t, operations.CloneRows, nestedRows())
	expectClone(t, operations.CloneFolder, nestedFolder())
	expectClone(t, operations.CloneFile, schemas.File{Folder: nestedFolder()})
	expectClone(t, operations.CloneChoices, nestedChoices())
}

func TestClone_KeepsWhatIsAbsentOrNull(t *testing.T) {
	expectClone(t, operations.ClonePresences, schemas.Presences{})
	expectClone(t, operations.CloneRows, schemas.Rows{EitherRows: seampact.Null[[][]string]()})
	expectClone(t, operations.CloneFolder, schemas.Folder{Parent: seampact.Null[*schemas.Folder]()})
	expectClone(t, operations.CloneChoices, schemas.Choices{EitherChoice: seampact.Null[schemas.Choice]()})
}

func TestClone_KeepsTheInputFromTheChangesOfARule(t *testing.T) {
	folder, rows := nestedFolder(), nestedRows()
	rule := func(folder schemas.Folder, rows schemas.Rows) {
		folder.Next.Children[0].Name = "changed"
		folder.Children[1] = schemas.Folder{}
		rows.RequiredRows[0][1] = "changed"
		(*rows.NullableRows)[0] = nil
	}

	rule(operations.CloneFolder(folder), operations.CloneRows(rows))

	if !reflect.DeepEqual(folder, nestedFolder()) || !reflect.DeepEqual(rows, nestedRows()) {
		t.Errorf("the rule changed the input: %+v, %+v", folder, rows)
	}
}
