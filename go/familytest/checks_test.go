package familytest_test

import (
	"context"
	"net/http"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/presences/operations"
	"github.com/jubasse/seampact/go/familytest/generated/presences/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

const (
	unlisted  = schemas.Level("secret")
	notListed = ": the value is not in the enum Level"
	noChoice  = ": the value is not a variant of the union Choice"
	noBranch  = ": the value is not a variant of the union Branch"
	tooDeep   = ": the value nests more than 10000 levels, or holds itself"
)

// encoderDepth is the number of objects within each other that encoding/json still writes.
const encoderDepth = 10000

func validPresences(t *testing.T) schemas.Presences {
	t.Helper()

	presences := readPresences(t)
	presences.RequiredLevel = schemas.LevelHigh

	return presences
}

func validChoices() schemas.Choices {
	return schemas.Choices{RequiredChoice: schemas.ChoiceItemVariant{}}
}

func treeOf(depth int) schemas.Tree {
	tree := schemas.Tree{Level: schemas.LevelHigh}

	for range depth - 1 {
		tree = schemas.Tree{Level: schemas.LevelHigh, Next: new(tree)}
	}

	return tree
}

func treeInItself() schemas.Tree {
	tree := treeOf(1)
	tree.Next = &tree

	return tree
}

func treeInItsBranches() schemas.Tree {
	tree := treeOf(1)
	tree.Branches = make([]schemas.Branch, 1)
	tree.Branches[0] = schemas.BranchTreeVariant{Value: tree}

	return tree
}

func folderInItself() schemas.Folder {
	folder := schemas.Folder{Name: "root"}
	folder.Next = &folder

	return folder
}

func expectRefusal[T any](t *testing.T, check func(T) error, value T, want string) {
	t.Helper()

	err := check(value)

	switch {
	case want == "" && err != nil:
		t.Errorf("got the error %q, want none", err)
	case want != "" && (err == nil || err.Error() != "100% at #"+want):
		t.Errorf("got the error %v, want the end %q", err, want)
	}
}

func TestCheck_NamesAnEnumValueTheContractDoesNotList(t *testing.T) {
	tests := map[string]func(*schemas.Presences){
		"":               func(*schemas.Presences) {},
		"/requiredLevel": func(value *schemas.Presences) { value.RequiredLevel = "" },
		"/optionalLevel": func(value *schemas.Presences) { value.OptionalLevel = new(unlisted) },
		"/nullableLevel": func(value *schemas.Presences) { value.NullableLevel = new(unlisted) },
		"/eitherLevel":   func(value *schemas.Presences) { value.EitherLevel = seampact.Some(unlisted) },
	}

	for pointer, edit := range tests {
		t.Run(pointer, func(t *testing.T) {
			presences := validPresences(t)
			edit(&presences)

			want := pointer
			if pointer != "" {
				want += notListed
			}

			expectRefusal(t, operations.CheckPresences, presences, want)
		})
	}
}

func TestCheck_NamesAUnionWithoutAVariant(t *testing.T) {
	var none *schemas.ChoiceItemVariant

	tests := map[string]struct {
		edit func(*schemas.Choices)
		want string
	}{
		"nil where it may be absent or null": {
			edit: func(value *schemas.Choices) {
				value.EitherChoice = seampact.Null[schemas.Choice]()
				value.List = []schemas.Choice{nil}
			},
		},
		"a pointer to a variant": {
			edit: func(value *schemas.Choices) { value.RequiredChoice = &schemas.ChoiceFolderVariant{} },
		},
		"nil": {
			edit: func(value *schemas.Choices) { value.RequiredChoice = nil },
			want: "/requiredChoice" + noChoice,
		},
		"a nil pointer": {
			edit: func(value *schemas.Choices) { value.RequiredChoice = none },
			want: "/requiredChoice" + noChoice,
		},
		"a nil pointer where null is allowed": {
			edit: func(value *schemas.Choices) { value.List = []schemas.Choice{nil, none} },
			want: "/list/1" + noChoice,
		},
	}

	for name, test := range tests {
		t.Run(name, func(t *testing.T) {
			choices := validChoices()
			test.edit(&choices)

			expectRefusal(t, operations.CheckChoices, choices, test.want)
		})
	}
}

func TestCheck_NamesThePlaceInListsAndTrees(t *testing.T) {
	high := schemas.LevelHigh
	branch := schemas.BranchTreeVariant{Value: schemas.Tree{Level: high, Branches: []schemas.Branch{nil}}}
	leaf := schemas.Tree{Level: unlisted}

	expectRefusal(t, operations.CheckGrid, schemas.Grid{Rows: [][]schemas.Level{nil, {high, unlisted}}}, "/rows/1/1"+notListed)
	expectRefusal(t, operations.CheckGrid, schemas.Grid{Holes: []*[]*schemas.Level{nil, {nil, new(unlisted)}}}, "/holes/1/1"+notListed)
	expectRefusal(t, operations.CheckGrid, schemas.Grid{Choices: []schemas.Choice{nil}}, "/choices/0"+noChoice)
	expectRefusal(t, operations.CheckGrid, schemas.Grid{X50: new(unlisted)}, "/50%~1~0"+notListed)

	expectRefusal(t, operations.CheckTree, schemas.Tree{Level: high, Next: &leaf}, "/next/level"+notListed)
	expectRefusal(t, operations.CheckTree, schemas.Tree{Level: high, Branches: []schemas.Branch{branch}}, "/branches/0/branches/0"+noBranch)
	expectRefusal(t, operations.CheckTree, schemas.Tree{Level: high, Branches: []schemas.Branch{&branch}}, "/branches/0/branches/0"+noBranch)
	expectRefusal(t, operations.CheckForest, schemas.Forest{Trees: []schemas.Tree{treeOf(2), {}}}, "/trees/1/level"+notListed)
}

func TestCheck_EntersARecursiveVariantFromAUnionOutsideItsCycle(t *testing.T) {
	entryOf := func(tree schemas.Tree) schemas.Entry { return schemas.EntryTreeVariant{Value: tree} }
	wrong := treeOf(2)
	wrong.Next.Level = unlisted

	expectRefusal(t, operations.CheckEntry, entryOf(wrong), "/next/level"+notListed)
	expectRefusal(t, operations.CheckEntry, entryOf(treeInItself()), tooDeep)
	expectRefusal(t, operations.CheckEntry, entryOf(treeOf(encoderDepth)), "")
	expectRefusal(t, operations.CheckEntry, entryOf(treeOf(encoderDepth+1)), tooDeep)
}

func TestCheck_EndsOnAValueThatHoldsItself(t *testing.T) {
	expectRefusal(t, operations.CheckTree, treeInItself(), tooDeep)
	expectRefusal(t, operations.CheckTree, treeInItsBranches(), tooDeep)
	expectRefusal(t, operations.CheckForest, schemas.Forest{Trees: []schemas.Tree{treeInItself()}}, "/trees/0"+tooDeep)
	expectRefusal(t, operations.CheckTree, treeOf(encoderDepth), "")
}

// serveReply serves the reply body as generated steps do: the check, then the encoder.
func serveReply[T any](t *testing.T, check func(T) error, body T) (response seampact.StoredResponse, reported []error) {
	t.Helper()

	operation := &seampact.Operation{
		ID:        "readTree",
		Method:    http.MethodGet,
		Request:   seampact.RequestContract{Template: "/v1/tree"},
		Responses: []seampact.ResponseContract{{Status: http.StatusOK, Media: "application/json"}},
		ErrorFormat: &seampact.ErrorFormat{
			Media: "application/json",
			Body: seampact.TemplateObject{Members: []seampact.TemplateMember{
				{Name: seampact.TemplateText("code"), Value: seampact.TemplateSlot{Slot: "code"}},
			}},
		},
	}
	api := &seampact.API{
		ID:            "trees",
		BasePaths:     []string{"/v1"},
		ErrorFormat:   operation.ErrorFormat,
		InternalError: &seampact.ErrorContract{Code: "api.internal", Status: http.StatusInternalServerError, Nature: "failed"},
		Operations:    []*seampact.Operation{operation},
	}
	request := seampact.Request{
		Method:       http.MethodGet,
		ReceivedPath: "/v1/tree",
		Header:       http.Header{},
		ReportUnexpected: func(err error, _ seampact.Failure) {
			reported = append(reported, err)
		},
	}

	outcome := seampact.Serve(func() context.Context { return t.Context() }, api, operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) {
			if err := check(body); err != nil {
				return seampact.StoredResponse{}, err
			}

			return x.Reply(seampact.Reply{Status: http.StatusOK, Body: body})
		})

	return outcome.Response, reported
}

func expectReply[T any](t *testing.T, check func(T) error, body T, wantStatus int, wantReport string) {
	t.Helper()

	response, reported := serveReply(t, check, body)

	if response.Status != wantStatus {
		t.Fatalf("got the status %d, want %d", response.Status, wantStatus)
	}

	if wantStatus == http.StatusOK {
		if len(reported) > 0 {
			t.Errorf("got the reports %v, want none", reported)
		}

		return
	}

	if string(response.Body) != `{"code":"api.internal"}` {
		t.Errorf("got the body %s, want the api's internal error", response.Body)
	}

	if len(reported) != 1 || !strings.Contains(reported[0].Error(), wantReport) {
		t.Errorf("got the reports %v, want one that holds %q", reported, wantReport)
	}
}

func TestServe_AnswersARefusedReplyWithTheInternalError(t *testing.T) {
	expectReply(t, operations.CheckTree, treeOf(2), http.StatusOK, "")
	expectReply(t, operations.CheckTree, schemas.Tree{}, http.StatusInternalServerError, "#/level"+notListed)
	expectReply(t, operations.CheckChoices, schemas.Choices{}, http.StatusInternalServerError, "#/requiredChoice"+noChoice)
}

func TestServe_SurvivesAReplyThatHoldsItself(t *testing.T) {
	expectReply(t, operations.CheckTree, treeInItself(), http.StatusInternalServerError, tooDeep)
	// Nothing in a folder needs a check: the encoder alone refuses it.
	expectReply(t, operations.CheckFolder, folderInItself(), http.StatusInternalServerError, "cycle")
}

func TestServe_RefusesOnlyTheDepthTheEncoderRefuses(t *testing.T) {
	withoutCheck := func(schemas.Tree) error { return nil }

	expectReply(t, operations.CheckTree, treeOf(encoderDepth), http.StatusOK, "")
	expectReply(t, operations.CheckTree, treeOf(encoderDepth+1), http.StatusInternalServerError, tooDeep)
	expectReply(t, withoutCheck, treeOf(encoderDepth+1), http.StatusInternalServerError, "exceeded max depth")
}
