package seampact

import (
	"fmt"
	"testing"
)

func TestDecideField(t *testing.T) {
	withPointer := TemplateObject{Members: []TemplateMember{slotMember("pointer")}}
	withParams := lockedError{api: "tasks", code: "tasks.locked", params: map[string]any{"lockedBy": "u_1", "pointer": "/app"}}

	for _, test := range []struct {
		name   string
		role   RefusalContract
		denied lockedError
		params string
	}{
		{
			"the contract's pointer wins over the denial's",
			RefusalContract{Error: &ErrorContract{Code: "tasks.locked"}, Params: withPointer},
			withParams,
			`,"lockedBy":"u_1","pointer":"/effort"`,
		},
		{
			"a denial without parameters",
			RefusalContract{Error: &ErrorContract{Code: "tasks.locked"}, Params: withPointer},
			lockedError{api: "tasks", code: "tasks.locked"},
			`,"pointer":"/effort"`,
		},
		{
			"the role has another code",
			RefusalContract{Error: &ErrorContract{Code: "tasks.notFound"}, Params: withPointer},
			withParams,
			`,"lockedBy":"u_1","pointer":"/app"`,
		},
		{
			"the role writes no parameters",
			RefusalContract{Error: &ErrorContract{Code: "tasks.locked"}},
			withParams,
			`,"lockedBy":"u_1","pointer":"/app"`,
		},
	} {
		t.Run(test.name, func(t *testing.T) {
			api, update := tasksAPI()
			update.ErrorFormat = problemFormat
			test.role.Role = RefusalForbidden
			update.Refusals = append(update.Refusals, test.role)

			failure := api.failure(update, DecideField("/effort", Undecided, fmt.Errorf("closed: %w", test.denied), "tasks.locked"))
			want := `{"status":409,"code":"tasks.locked","nature":"refused"` + test.params + `}`

			if string(failure.reply.Body) != want || failure.unexpected != nil {
				t.Errorf("got %s and %v, want %s", failure.reply.Body, failure.unexpected, want)
			}
		})
	}
}

func TestDecideField_FillsARequiredParameter(t *testing.T) {
	api, update := tasksAPI()
	locked := update.Errors[1]
	locked.RequiredParams = []string{"pointer"}
	update.Refusals = append(update.Refusals, RefusalContract{
		Role: RefusalForbidden, Error: locked, Params: TemplateObject{Members: []TemplateMember{slotMember("pointer")}},
	})

	denied := lockedError{api: "tasks", code: "tasks.locked"}

	failure := api.failure(update, DecideField("/effort", Undecided, denied, "tasks.locked"))
	if failure.reply.Status != 409 || failure.unexpected != nil {
		t.Errorf("got %d and %v, want the denial", failure.reply.Status, failure.unexpected)
	}
}

func TestDecideField_WithoutADenial(t *testing.T) {
	if err := DecideField("/effort", Allow, nil, "tasks.locked"); err != nil {
		t.Errorf("got %v for an allowance", err)
	}

	assertHookError(t, DecideField("/effort", Undecided, nil), errNoAnswer)
	assertHookError(t, DecideField("/effort", Undecided, errDatabase, "tasks.locked"), errDatabase)
	assertHookError(t, DecideField("/effort", Undecided, lockedError{api: "tasks", code: "tasks.notFound"}, "tasks.locked"), nil)
}
