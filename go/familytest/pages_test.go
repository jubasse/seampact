package familytest_test

// The generated pages, served through seampact.Serve. The expected bodies and links are those of the shared cases of
// the paging api for the package taskspaging, and those of the page reply of the Node runtime for the package pages.

import (
	"context"
	"encoding/json/v2"
	"net/http"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/pages"
	"github.com/jubasse/seampact/go/familytest/generated/pages/schemas"
	"github.com/jubasse/seampact/go/familytest/generated/reference/taskspaging"
	pagingschemas "github.com/jubasse/seampact/go/familytest/generated/reference/taskspaging/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

const (
	noteID   = "30000000-0000-4000-8000-000000000001"
	noteBody = `{"noteId":"` + noteID + `","text":"Note"}`
	feedPath = "/api/paging/v1/notes"
)

// notes are count notes, a nil slice for none.
func notes(count int) []schemas.Note {
	var list []schemas.Note

	for range count {
		list = append(list, schemas.Note{NoteID: noteID, Text: "Note"})
	}

	return list
}

// listOf is the JSON list of count notes.
func listOf(count int) string {
	return "[" + strings.Join(slices.Repeat([]string{noteBody}, count), ",") + "]"
}

// answeredPages answers each list of the package pages with the page its fields say.
type answeredPages struct {
	items          []schemas.Note
	total          uint64
	nextCursor     *string
	previousCursor *string
	// accepted has listEvents answer its success without a page.
	accepted bool
	failure  error
}

func (a answeredPages) ListCapped(context.Context, pages.ListCappedInput) (pages.ListCappedResult, error) {
	return pages.ListCappedResponse200{Body: pages.ListCappedPage{Items: a.items, Total: a.total}}, a.failure
}

func (a answeredPages) ListChanges(context.Context, pages.ListChangesInput) (pages.ListChangesResult, error) {
	page := pages.ListChangesPage{Items: a.items, Total: a.total}

	return pages.ListChangesResponse200{Body: page, XFeed: "all"}, a.failure
}

func (a answeredPages) ListEvents(context.Context, pages.ListEventsInput) (pages.ListEventsResult, error) {
	if a.failure != nil {
		return nil, a.failure
	}

	if a.accepted {
		return pages.ListEventsResponse202{Body: schemas.Note{NoteID: noteID, Text: "Note"}}, nil
	}

	return pages.ListEventsResponse200{Body: pages.ListEventsPage{Items: a.items, Complete: true}}, nil
}

func (a answeredPages) ListNotes(context.Context, pages.ListNotesInput) (pages.ListNotesResult, error) {
	page := pages.ListNotesPage{Items: a.items, Total: a.total}

	return pages.ListNotesResponse200{Body: page, XNotebook: "work"}, a.failure
}

func (a answeredPages) ListThreads(context.Context, pages.ListThreadsInput) (pages.ListThreadsResult, error) {
	page := pages.ListThreadsPage{Items: a.items, NextCursor: a.nextCursor, PreviousCursor: a.previousCursor}

	return pages.ListThreadsResponse200{Body: page}, a.failure
}

type pagesHooks struct{}

func (pagesHooks) AuthenticateUser(*http.Request, pages.AuthenticateUserRequest) (*schemas.UserPrincipal, error) {
	return &schemas.UserPrincipal{UserID: userID}, nil
}

// pageDoor is a generated function that serves one operation of the package pages.
type pageDoor func(
	c *http.Request, x *seampact.Exchange, handlers pages.Handlers, hooks pages.Hooks,
	store seampact.IdempotencyStore, rules pages.InputRules,
) (seampact.StoredResponse, error)

var pageDoors = map[string]pageDoor{
	"listCapped":  pages.ServeListCapped,
	"listChanges": pages.ServeListChanges,
	"listEvents":  pages.ServeListEvents,
	"listNotes":   pages.ServeListNotes,
	"listThreads": pages.ServeListThreads,
}

// servedPage is the answer to one list of the package pages, asked with the query.
func servedPage(
	t *testing.T, operationID, query string, handlers answeredPages,
) (seampact.StoredResponse, []error) {
	t.Helper()

	operation := operationNamed(t, pages.Operations(), operationID)
	sent := accessRequest{operation: operationID, path: operation.Request.Template, query: query, headers: bearer()}

	return servedReplyOf(t, pages.API(), operation, sent, func(c *http.Request, x *seampact.Exchange) (seampact.StoredResponse, error) {
		return pageDoors[operationID](c, x, handlers, pagesHooks{}, nil, pages.InputRules{})
	})
}

// wantedPage is a 200 with its body and its Link header, empty for none.
type wantedPage struct {
	body string
	link string
}

func assertPage(t *testing.T, reply seampact.StoredResponse, unexpected []error, want wantedPage) {
	t.Helper()

	assertReports(t, unexpected, 0)

	if reply.Status != http.StatusOK || string(reply.Body) != want.body {
		t.Errorf("the answer is %d %s, want 200 %s", reply.Status, reply.Body, want.body)
	}

	if link := strings.Join(reply.Header.Values("Link"), " | "); link != want.link {
		t.Errorf("the Link is %q, want %q", link, want.link)
	}
}

func assertHeader(t *testing.T, reply seampact.StoredResponse, name, want string) {
	t.Helper()

	if got := reply.Header.Get(name); got != want {
		t.Errorf("the header %s is %q, want %q", name, got, want)
	}
}

// relations writes a Link header: relations("next", "page=2") is the link to the next page.
func relations(pairs ...string) string {
	written := make([]string, 0, len(pairs)/2)

	for pair := range slices.Chunk(pairs, 2) {
		written = append(written, `<?`+pair[1]+`>; rel="`+pair[0]+`"`)
	}

	return strings.Join(written, ", ")
}

// numberedBody is the body of the style which writes the links and the counts beside the items.
func numberedBody(count int, links, counts string) string {
	return `{"data":` + listOf(count) + `,"links":{` + links + `},"meta":{` + counts + `}}`
}

func TestANumberedPageLinksAndCountsFromTheRequest(t *testing.T) {
	const path = `"path":"` + feedPath + `",`

	cases := map[string]struct {
		query string
		items int
		total uint64
		body  string
	}{
		"the first page": {"", 10, 25, numberedBody(10,
			`"first":"?page=1","last":"?page=3","prev":null,"next":"?page=2"`,
			`"current_page":1,"from":1,"last_page":3,`+path+`"per_page":10,"to":10,"total":25`)},
		"a middle page": {"page=2", 10, 25, numberedBody(10,
			`"first":"?page=1","last":"?page=3","prev":"?page=1","next":"?page=3"`,
			`"current_page":2,"from":11,"last_page":3,`+path+`"per_page":10,"to":20,"total":25`)},
		"the last page": {"page=3", 5, 25, numberedBody(5,
			`"first":"?page=1","last":"?page=3","prev":"?page=2","next":null`,
			`"current_page":3,"from":21,"last_page":3,`+path+`"per_page":10,"to":25,"total":25`)},
		"a page past the last one": {"page=9", 0, 25, numberedBody(0,
			`"first":"?page=1","last":"?page=3","prev":"?page=8","next":null`,
			`"current_page":9,"from":null,"last_page":3,`+path+`"per_page":10,"to":null,"total":25`)},
		"an empty list": {"", 0, 0, numberedBody(0,
			`"first":"?page=1","last":"?page=1","prev":null,"next":null`,
			`"current_page":1,"from":null,"last_page":0,`+path+`"per_page":10,"to":null,"total":0`)},
		"a total lower than what is served": {"page=2", 10, 3, numberedBody(10,
			`"first":"?page=1","last":"?page=1","prev":"?page=1","next":null`,
			`"current_page":2,"from":11,"last_page":1,`+path+`"per_page":10,"to":20,"total":3`)},
	}

	for name, each := range cases {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedPage(t, "listNotes", each.query,
				answeredPages{items: notes(each.items), total: each.total})

			assertPage(t, reply, unexpected, wantedPage{body: each.body})
			assertHeader(t, reply, "X-Notebook", "work")
		})
	}
}

func TestALargerLimitIsSeenClampedInTheLinks(t *testing.T) {
	cases := map[string]struct {
		query string
		items int
		link  string
	}{
		"the first page": {"per_page=500", 10, relations(
			"next", "per_page=500&page=2", "first", "per_page=500&page=1", "last", "per_page=500&page=3")},
		"a middle page": {"per_page=500&page=2", 10, relations(
			"next", "per_page=500&page=3", "prev", "per_page=500&page=1",
			"first", "per_page=500&page=1", "last", "per_page=500&page=3")},
		"the last page": {"page=3&per_page=500", 5, relations(
			"prev", "per_page=500&page=2", "first", "per_page=500&page=1", "last", "per_page=500&page=3")},
	}

	for name, each := range cases {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedPage(t, "listCapped", each.query,
				answeredPages{items: notes(each.items), total: 25})

			assertPage(t, reply, unexpected, wantedPage{body: listOf(each.items), link: each.link})
		})
	}
}

func TestAPageByOffsetLinksByOffset(t *testing.T) {
	cases := map[string]struct {
		query string
		items int
		total uint64
		link  string
	}{
		"the first page": {"", 10, 25, relations(
			"next", "offset=10", "first", "offset=0", "last", "offset=20")},
		"a middle page": {"offset=10", 10, 25, relations(
			"next", "offset=20", "prev", "offset=0", "first", "offset=0", "last", "offset=20")},
		"the last page": {"offset=20", 5, 25, relations(
			"prev", "offset=10", "first", "offset=0", "last", "offset=20")},
		"an offset between two pages, with a clamped limit": {"offset=5&limit=500", 10, 25, relations(
			"next", "limit=500&offset=15", "prev", "limit=500&offset=0",
			"first", "limit=500&offset=0", "last", "limit=500&offset=20")},
		"an offset past the last page": {"offset=100", 0, 25, relations(
			"prev", "offset=90", "first", "offset=0", "last", "offset=20")},
		"an empty list": {"", 0, 0, relations("first", "offset=0", "last", "offset=0")},
		"a total lower than what is served": {"offset=10", 10, 3, relations(
			"prev", "offset=0", "first", "offset=0", "last", "offset=0")},
	}

	for name, each := range cases {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedPage(t, "listChanges", each.query,
				answeredPages{items: notes(each.items), total: each.total})

			assertPage(t, reply, unexpected, wantedPage{body: listOf(each.items), link: each.link})
			assertHeader(t, reply, "X-Total-Count", strconv.FormatUint(each.total, 10))
			assertHeader(t, reply, "X-Feed", "all")
		})
	}
}

func TestAPageByCursorLinksWithTheTokensOfTheHandler(t *testing.T) {
	odd, next, previous := "a/b c&d=e+é", "n", "p"

	cases := map[string]struct {
		query    string
		items    int
		next     *string
		previous *string
		link     string
	}{
		"the first page": {
			"limit=2", 2, &odd, nil,
			relations("next", "limit=2&starting_after=a%2Fb%20c%26d%3De%2B%C3%A9"),
		},
		"a middle page": {
			"starting_after=x&limit=2", 2, &next, &previous,
			relations("next", "limit=2&starting_after=n", "prev", "limit=2&ending_before=p"),
		},
		"the last page": {
			"ending_before=x&limit=2", 1, nil, &previous,
			relations("prev", "limit=2&ending_before=p"),
		},
		"an empty list": {"", 0, nil, nil, ""},
	}

	for name, each := range cases {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedPage(t, "listThreads", each.query,
				answeredPages{items: notes(each.items), nextCursor: each.next, previousCursor: each.previous})

			assertPage(t, reply, unexpected, wantedPage{body: listOf(each.items), link: each.link})
		})
	}
}

func TestTheLinksKeepTheQueryAsTheClientWroteIt(t *testing.T) {
	const (
		query = `q=a%2Fb+c&tag=x&page=2&tag=y%20z&per_page=2&tag=%C3%A9'(<>"`
		kept  = `q=a%2Fb+c&tag=x&tag=y%20z&per_page=2&tag=%C3%A9'(%3C%3E%22`
	)

	reply, unexpected := servedPage(t, "listNotes", query, answeredPages{items: notes(2), total: 5})

	assertPage(t, reply, unexpected, wantedPage{body: numberedBody(2,
		`"first":"?`+kept+`&page=1","last":"?`+kept+`&page=3","prev":"?`+kept+`&page=1","next":"?`+kept+`&page=3"`,
		`"current_page":2,"from":3,"last_page":3,"path":"`+feedPath+`","per_page":2,"to":4,"total":5`)})
}

func TestAnItemKeepsAMemberOfAnyNameAndASchemaNamedAsAPage(t *testing.T) {
	odd := "a~b"
	items := []schemas.Note{{NoteID: noteID, Text: "Note", XY: &odd, Origin: &schemas.ListNotesPage{Shelf: "top"}}}

	reply, unexpected := servedPage(t, "listThreads", "", answeredPages{items: items})

	assertPage(t, reply, unexpected, wantedPage{
		body: `[{"noteId":"` + noteID + `","text":"Note","x/y":"a~b","origin":{"shelf":"top"}}]`,
	})
}

func TestALimitTheContractRefusesIsThe400(t *testing.T) {
	for _, query := range []string{"per_page=11", "per_page=0", "per_page=ten", "page=0"} {
		t.Run(query, func(t *testing.T) {
			reply, unexpected := servedPage(t, "listNotes", query, answeredPages{})

			assertReplyCode(t, reply, http.StatusBadRequest, "api.schema_invalid")
			assertReports(t, unexpected, 0)
		})
	}
}

func TestASuccessWithoutAPageIsSentAsItIs(t *testing.T) {
	reply, unexpected := servedPage(t, "listEvents", "", answeredPages{accepted: true})

	assertReports(t, unexpected, 0)

	if reply.Status != http.StatusAccepted || string(reply.Body) != noteBody || reply.Header.Get("Link") != "" {
		t.Errorf("the answer is %d %s with the Link %q, want 202 %s and none",
			reply.Status, reply.Body, reply.Header.Get("Link"), noteBody)
	}
}

func TestAPageOperationAnswersTheErrorItDeclares(t *testing.T) {
	reply, unexpected := servedPage(t, "listEvents", "", answeredPages{failure: pages.APICursorTooOldError{}})

	assertReplyCode(t, reply, http.StatusGone, "api.cursor_too_old")
	assertReports(t, unexpected, 0)
}

// answeredPaging answers each list of the package taskspaging with one note of the text, and with what its fields say.
type answeredPaging struct {
	text      string
	more      bool
	complete  bool
	nextSince string
}

func (a answeredPaging) items() []pagingschemas.Note {
	if a.text == "" {
		return nil
	}

	return []pagingschemas.Note{{NoteID: noteID, Text: a.text}}
}

func (a answeredPaging) ListCapped(context.Context, taskspaging.ListCappedInput) (taskspaging.ListCappedResult, error) {
	return taskspaging.ListCappedResponse200{Body: taskspaging.ListCappedPage{Items: a.items(), More: a.more}}, nil
}

func (a answeredPaging) ListChanges(
	context.Context, taskspaging.ListChangesInput,
) (taskspaging.ListChangesResult, error) {
	page := taskspaging.ListChangesPage{Items: a.items(), Complete: a.complete, NextSince: a.nextSince}

	return taskspaging.ListChangesResponse200{Body: page}, nil
}

func (a answeredPaging) ListEvents(context.Context, taskspaging.ListEventsInput) (taskspaging.ListEventsResult, error) {
	page := taskspaging.ListEventsPage{Items: a.items(), Complete: a.complete, NextSince: a.nextSince}

	return taskspaging.ListEventsResponse200{Body: page}, nil
}

func (a answeredPaging) ListNotes(context.Context, taskspaging.ListNotesInput) (taskspaging.ListNotesResult, error) {
	return taskspaging.ListNotesResponse200{Body: taskspaging.ListNotesPage{Items: a.items(), More: a.more}}, nil
}

type pagingHooks struct{}

func (pagingHooks) AuthenticateUser(
	*http.Request, taskspaging.AuthenticateUserRequest,
) (*pagingschemas.UserPrincipal, error) {
	return &pagingschemas.UserPrincipal{UserID: userID}, nil
}

// pagingDoor is a generated function that serves one operation of the package taskspaging.
type pagingDoor func(
	c *http.Request, x *seampact.Exchange, handlers taskspaging.Handlers, hooks taskspaging.Hooks,
	store seampact.IdempotencyStore, rules taskspaging.InputRules,
) (seampact.StoredResponse, error)

var pagingDoors = map[string]pagingDoor{
	"listCapped":  taskspaging.ServeListCapped,
	"listChanges": taskspaging.ServeListChanges,
	"listEvents":  taskspaging.ServeListEvents,
	"listNotes":   taskspaging.ServeListNotes,
}

func servedPaging(
	t *testing.T, operationID, query string, handlers answeredPaging,
) (seampact.StoredResponse, []error) {
	t.Helper()

	operation := operationNamed(t, taskspaging.Operations(), operationID)
	sent := accessRequest{operation: operationID, path: operation.Request.Template, query: query, headers: bearer()}

	return servedReplyOf(t, taskspaging.API(), operation, sent, func(c *http.Request, x *seampact.Exchange) (seampact.StoredResponse, error) {
		return pagingDoors[operationID](c, x, handlers, pagingHooks{}, nil, taskspaging.InputRules{})
	})
}

// pagingNote is the JSON list of the one note a handler of taskspaging answers, empty without a text.
func pagingNote(text string) string {
	if text == "" {
		return "[]"
	}

	return `[{"noteId":"` + noteID + `","text":"` + text + `"}]`
}

func TestTheSharedCasesOfThePagingApiAreAnswered(t *testing.T) {
	stripe := func(text string, more bool) string {
		return `{"object":"list","data":` + pagingNote(text) + `,"has_more":` + strconv.FormatBool(more) +
			`,"url":"` + feedPath + `"}`
	}
	changes := func(text string, complete bool) string {
		return `{"items":` + pagingNote(text) + `,"next":"changes-2","complete":` + strconv.FormatBool(complete) +
			`,"limit":10}`
	}
	capped := func(text string, more bool) string {
		return `{"data":` + pagingNote(text) + `,"has_more":` + strconv.FormatBool(more) + `,"limit":10}`
	}

	cases := map[string]struct {
		operation string
		query     string
		handlers  answeredPaging
		body      string
	}{
		"the first page by cursor": {
			"listNotes", "",
			answeredPaging{text: "First note", more: true},
			stripe("First note", true),
		},
		"the page after a cursor, the last one": {
			"listNotes", "starting_after=" + noteID,
			answeredPaging{text: "Second note"},
			stripe("Second note", false),
		},
		"the page before a cursor": {
			"listNotes", "ending_before=" + noteID,
			answeredPaging{text: "Before the second note"},
			stripe("Before the second note", false),
		},
		"the first changes, more to come": {
			"listChanges", "",
			answeredPaging{text: "limit 10", nextSince: "changes-2"},
			changes("limit 10", false),
		},
		"more changes after a token": {
			"listChanges", "since=changes-1",
			answeredPaging{text: "limit 10", nextSince: "changes-2"},
			changes("limit 10", false),
		},
		"every change included": {
			"listChanges", "since=changes-2",
			answeredPaging{complete: true, nextSince: "changes-2"},
			changes("", true),
		},
		"the changes since an instant": {
			"listEvents", "since=2026-10-18T09:00:00Z",
			answeredPaging{text: "since then", complete: true, nextSince: "changes-2"},
			changes("since then", true),
		},
		"a first numbered page, with a limit above the maximum": {
			"listCapped", "limit=500",
			answeredPaging{text: "limit 10", more: true},
			capped("limit 10", true),
		},
		"a middle numbered page": {
			"listCapped", "page=2",
			answeredPaging{text: "limit 10", more: true},
			capped("limit 10", true),
		},
		"a last numbered page": {
			"listCapped", "page=3",
			answeredPaging{text: "limit 10"},
			capped("limit 10", false),
		},
	}

	for name, each := range cases {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedPaging(t, each.operation, each.query, each.handlers)

			assertPage(t, reply, unexpected, wantedPage{body: each.body})
		})
	}
}

// A changes feed cannot be answered without the token of the next ones, as on Node.
func TestAChangesPageWithoutItsNextTokenIsUnexpected(t *testing.T) {
	for _, operation := range []string{"listChanges", "listEvents"} {
		t.Run(operation, func(t *testing.T) {
			reply, unexpected := servedPaging(t, operation, "", answeredPaging{complete: true})

			assertReplyCode(t, reply, http.StatusInternalServerError, "api.internal")
			assertReports(t, unexpected, 1)
		})
	}
}

// A page starts from one cursor. The issues and their order are those of the Rust runtime and of Node: the two cursors
// are refused after every other issue, and an empty one is a cursor sent.
func TestTwoCursorsAtOnceAreRefused(t *testing.T) {
	bothCursors := readIssue{Pointer: "/ending_before", Rule: "exclusiveCursors"}

	cases := map[string]struct {
		query  string
		issues []readIssue
	}{
		"the two cursors of the shared case": {
			"starting_after=" + noteID + "&ending_before=30000000-0000-4000-8000-000000000002",
			[]readIssue{bothCursors},
		},
		"beside other wrong parameters": {
			"starting_after=a&ending_before=b&limit=101&other=1",
			[]readIssue{{Pointer: "/limit", Rule: "maximum"}, {Pointer: "/other", Rule: "unknownKeys"}, bothCursors},
		},
		"an empty after cursor": {"starting_after=&ending_before=b", []readIssue{bothCursors}},
		"two empty cursors":     {"starting_after=&ending_before=", []readIssue{bothCursors}},
	}

	for name, each := range cases {
		t.Run(name, func(t *testing.T) {
			reply, unexpected := servedPaging(t, "listNotes", each.query, answeredPaging{})

			assertReplyCode(t, reply, http.StatusBadRequest, "api.schema_invalid")
			assertRefusedIssues(t, reply, each.issues...)
			assertReports(t, unexpected, 0)
		})
	}
}

func assertRefusedIssues(t *testing.T, reply seampact.StoredResponse, want ...readIssue) {
	t.Helper()

	var body struct {
		Issues []readIssue `json:"issues"`
	}

	if err := json.Unmarshal(reply.Body, &body); err != nil {
		t.Fatalf("the body %q is not JSON: %v", reply.Body, err)
	}

	if !slices.Equal(body.Issues, want) {
		t.Errorf("the issues are %v, want %v", body.Issues, want)
	}
}
