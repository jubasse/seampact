package familytest_test

import (
	"context"
	"errors"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
)

var errNotServed = errors.New("not served by this app")

// app implements the handlers as an app does: a struct per resource, all embedded in one.
type app struct {
	appHandlers
	channelsHandlers
	draftsHandlers
	hooksHandlers
	preferencesHandlers
	tasksHandlers
}

var _ calls.Handlers = app{}

type (
	appHandlers         struct{}
	channelsHandlers    struct{}
	draftsHandlers      struct{}
	hooksHandlers       struct{}
	preferencesHandlers struct{}
	tasksHandlers       struct{}
)

func (appHandlers) Health(context.Context, calls.HealthInput) (calls.HealthResult, error) {
	return nil, errNotServed
}

func (channelsHandlers) GetChannel(context.Context, calls.GetChannelInput) (calls.GetChannelResult, error) {
	return nil, errNotServed
}

func (channelsHandlers) ListChannels(context.Context, calls.ListChannelsInput) (calls.ListChannelsResult, error) {
	return nil, errNotServed
}

func (draftsHandlers) DiscardDraft(context.Context, calls.DiscardDraftInput) (calls.DiscardDraftResult, error) {
	return nil, errNotServed
}

func (draftsHandlers) DeleteDraft(context.Context, calls.DeleteDraftInput) (calls.DeleteDraftResult, error) {
	return nil, errNotServed
}

func (draftsHandlers) GetDraft(context.Context, calls.GetDraftInput) (calls.GetDraftResult, error) {
	return nil, errNotServed
}

func (hooksHandlers) Payments(context.Context, calls.PaymentsInput) (calls.PaymentsResult, error) {
	return nil, errNotServed
}

func (preferencesHandlers) GetPreferences(context.Context, calls.GetPreferencesInput) (calls.GetPreferencesResult, error) {
	return nil, errNotServed
}

func (preferencesHandlers) UpdatePreferences(context.Context, calls.UpdatePreferencesInput) (calls.UpdatePreferencesResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) ArchiveTask(context.Context, calls.ArchiveTaskInput) (calls.ArchiveTaskResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) AssignTask(context.Context, calls.AssignTaskInput) (calls.AssignTaskResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) CreateTask(context.Context, calls.CreateTaskInput) (calls.CreateTaskResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) ImportTasks(context.Context, calls.ImportTasksInput) (calls.ImportTasksResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) GetTask(_ context.Context, in calls.GetTaskInput) (calls.GetTaskResult, error) {
	return calls.GetTaskResponse200{Body: schemas.Task{TaskID: in.Path.TaskID}}, nil
}

func (tasksHandlers) GetTasksBatch(context.Context, calls.GetTasksBatchInput) (calls.GetTasksBatchResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) PreviewTasks(context.Context, calls.PreviewTasksInput) (calls.PreviewTasksResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) ListTasks(context.Context, calls.ListTasksInput) (calls.ListTasksResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) PurgeTask(context.Context, calls.PurgeTaskInput) (calls.PurgeTaskResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) ReadTask(context.Context, calls.ReadTaskInput) (calls.ReadTaskResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) ReviseTask(context.Context, calls.ReviseTaskInput) (calls.ReviseTaskResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) SearchTasks(context.Context, calls.SearchTasksInput) (calls.SearchTasksResult, error) {
	return nil, errNotServed
}

func (tasksHandlers) UpdateTask(context.Context, calls.UpdateTaskInput) (calls.UpdateTaskResult, error) {
	return nil, errNotServed
}

func TestHandlers_AnAppWithAStructPerResourceAnswersEachOperation(t *testing.T) {
	var handlers calls.Handlers = app{}

	result, err := handlers.GetTask(t.Context(), calls.GetTaskInput{Path: calls.GetTaskPath{TaskID: "t1"}})
	if err != nil {
		t.Fatal(err)
	}

	if response, isResponse := result.(calls.GetTaskResponse200); !isResponse || response.Body.TaskID != "t1" {
		t.Errorf("got %#v", result)
	}

	if _, err := handlers.ListChannels(t.Context(), calls.ListChannelsInput{}); !errors.Is(err, errNotServed) {
		t.Errorf("got the error %v", err)
	}
}
