package familytest_test

import (
	"context"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

// The rules an app writes take the types of the parts of the input they read.
var _ = calls.InputRules{
	CreateTask: calls.CreateTaskInputRules{
		Path:    func(context.Context, calls.CreateTaskPath) ([]seampact.Violation, error) { return nil, nil },
		Headers: func(context.Context, calls.CreateTaskHeaders) ([]seampact.Violation, error) { return nil, nil },
		Body:    func(context.Context, schemas.CreateTask) ([]seampact.Violation, error) { return nil, nil },
	},
	SearchTasks: calls.SearchTasksInputRules{
		Query: func(context.Context, calls.SearchTasksQuery) ([]seampact.Violation, error) { return nil, nil },
	},
}

func TestEachOperationIDIsTheContractsID(t *testing.T) {
	ids := map[calls.OperationID]bool{}

	for _, operation := range calls.Operations() {
		ids[calls.OperationID(operation.ID)] = true
	}

	for _, id := range []calls.OperationID{calls.OperationIDCreateTask, calls.OperationIDSearchTasks, calls.OperationIDHealth} {
		if !ids[id] {
			t.Errorf("no operation has the id %q", id)
		}
	}
}
