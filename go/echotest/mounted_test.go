package echotest_test

import (
	"context"
	"net/http"
	"testing"

	"github.com/jubasse/seampact/go/echotest/generated/reference/taskspaging"
	pagingschemas "github.com/jubasse/seampact/go/echotest/generated/reference/taskspaging/schemas"
	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

const (
	notesPath   = "/api/paging/v1/notes"
	twoNotes    = `[{"noteId":"n1","text":"first"},{"noteId":"n2","text":"second"}]`
	healthPath  = "/health"
	healthReply = "up"
)

// notesApp answers what listNotes calls. A call of another operation panics.
type notesApp struct {
	taskspaging.Handlers
}

func (notesApp) AuthenticateUser(*echo.Context, taskspaging.AuthenticateUserRequest) (*pagingschemas.UserPrincipal, error) {
	return &pagingschemas.UserPrincipal{UserID: userID}, nil
}

func (notesApp) ListNotes(context.Context, taskspaging.ListNotesInput) (taskspaging.ListNotesResult, error) {
	page := taskspaging.ListNotesPage{
		Items: []pagingschemas.Note{{NoteID: "n1", Text: "first"}, {NoteID: "n2", Text: "second"}},
		More:  true,
	}

	return taskspaging.ListNotesResponse200{Body: page}, nil
}

// api builds the api of taskspaging on this app. An unexpected error fails the test.
func (a notesApp) api(t *testing.T) *taskspaging.API {
	t.Helper()

	api, err := taskspaging.New(a, a, taskspaging.Options{
		OnUnexpectedError: func(_ *echo.Context, err error, _ seampact.Failure) {
			t.Errorf("unexpected error: %v", err)
		},
	})
	if err != nil {
		t.Fatal(err)
	}

	return api
}

func bearer() http.Header {
	return http.Header{"Authorization": {"Bearer token"}}
}

// The list declares no link: the page says where it is in its body, and the reply has no Link header.
func TestAPageIsServedAsItsListDeclaresIt(t *testing.T) {
	server := serveAPIs(t, echo.New(), notesApp{}.api(t))

	page := get(t, server, notesPath+"?limit=2", bearer())

	wantedBody := `{"object":"list","data":` + twoNotes + `,"has_more":true,"url":"` + notesPath + `"}`
	if page.status != http.StatusOK || page.body != wantedBody {
		t.Errorf("the answer is %d %s, want 200 %s", page.status, page.body, wantedBody)
	}

	if links := page.header.Values("Link"); len(links) != 0 {
		t.Errorf("the Link is %q, want none", links)
	}
}

func TestTwoApisLiveInOneAppBesideAHandWrittenRoute(t *testing.T) {
	var tasks app

	engine := echo.New()
	engine.GET(healthPath, func(c *echo.Context) error { return c.String(http.StatusOK, healthReply) })

	server := serveAPIs(t, engine, tasks.api(t), notesApp{}.api(t))

	if created := post(t, server, createTaskPath, createHeaders(), createTaskBody); created.status != http.StatusCreated {
		t.Errorf("createTask of the first api answers %d %s, want 201", created.status, created.body)
	}

	if page := get(t, server, notesPath+"?limit=2", bearer()); page.status != http.StatusOK {
		t.Errorf("listNotes of the second api answers %d %s, want 200", page.status, page.body)
	}

	if health := get(t, server, healthPath, http.Header{}); health.status != http.StatusOK || health.body != healthReply {
		t.Errorf("the hand-written route answers %d %s, want 200 %s", health.status, health.body, healthReply)
	}

	// Each ErrorHandler wraps the one before it: an api answers its own 404 as it declares it, echo answers the rest.
	unknownPaths := map[string]string{
		"/api/v1/nowhere":        `{"type":"api.not_found","status":404,"code":"api.not_found","nature":"refused"}`,
		"/api/paging/v1/nowhere": "",
		"/nowhere":               `{"message":"Not Found"}` + "\n",
	}

	for path, wanted := range unknownPaths {
		if missing := get(t, server, path, http.Header{}); missing.status != http.StatusNotFound || missing.body != wanted {
			t.Errorf("%s answers %d %q, want 404 %q", path, missing.status, missing.body, wanted)
		}
	}
}
