package familytest_test

import (
	"net/http"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
)

const otherUserID = "30000000-0000-4000-8000-000000000002"

// assertBound tells whether a request whose values are bound to its caller went on, or is refused without a reason.
func assertBound[Input any](t *testing.T, reply accessReply[Input], isTheirs bool) {
	t.Helper()

	if isTheirs {
		assertLetIn(t, reply)

		return
	}

	assertStopped(t, reply, http.StatusForbidden, "api.forbidden")

	if strings.Contains(string(reply.response.Body), "pointer") {
		t.Errorf("the answer names a restricted member: %s", reply.response.Body)
	}
}

func TestABoundValueIsThatOfTheCaller(t *testing.T) {
	for name, each := range map[string]struct {
		sent     string
		isTheirs bool
	}{
		"theirs":         {userID, true},
		"another user's": {otherUserID, false},
	} {
		t.Run(name, func(t *testing.T) {
			sent := writeRequest("assignTask", tasksPath+"/"+taskID+"/assign", `{"userId":"`+each.sent+`"}`)

			assertBound(t, servedAccess(t, sent, noRules(calls.CheckAssignTaskInput), &scriptedHooks{}), each.isTheirs)
		})
	}
}

func searchRequest(query, body string) accessRequest {
	sent := writeRequest("searchTasks", tasksPath+"/search", body)
	sent.query = "count=1&token=token-3" + query

	return sent
}

func TestABoundValueAbsentOrNullOnOneSideNeverMatches(t *testing.T) {
	deputy, unnamedDeputy := "deputy-1", ""

	for name, each := range map[string]struct {
		query    string
		body     string
		deputy   *string
		isTheirs bool
	}{
		"both theirs":                     {"&note=" + userID, `{"text":"deputy-1"}`, &deputy, true},
		"an optional member that differs": {"&note=" + userID, `{"text":"deputy-2"}`, &deputy, false},
		"an optional member not sent":     {"&note=" + userID, `{}`, &deputy, false},
		"an optional member sent as null": {"&note=" + userID, `{"text":null}`, &deputy, false},
		"a null that reads as an empty text": {
			"&note=" + userID, `{"text":null}`, &unnamedDeputy, false,
		},
		"a member null for the caller": {"&note=" + userID, `{"text":"deputy-1"}`, nil, false},
		"a member null for the caller, sent empty": {
			"&note=" + userID, `{"text":""}`, nil, false,
		},
		"a member null for the caller and not sent": {"&note=" + userID, `{}`, nil, false},
		"a member null on both sides":               {"&note=" + userID, `{"text":null}`, nil, false},
		"a parameter that differs":                  {"&note=" + otherUserID, `{"text":"deputy-1"}`, &deputy, false},
		"a parameter not sent":                      {"", `{"text":"deputy-1"}`, &deputy, false},
	} {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{authenticateUser: func() (*schemas.UserPrincipal, error) {
				return &schemas.UserPrincipal{UserID: userID, DeputyID: each.deputy}, nil
			}}
			sent := searchRequest(each.query, each.body)

			assertBound(t, servedAccess(t, sent, noRules(calls.CheckSearchTasksInput), hooks), each.isTheirs)
		})
	}
}

func TestAGuestMatchesNoBoundValue(t *testing.T) {
	for name, each := range map[string]struct {
		headers   map[string]string
		principal string
		isTheirs  bool
	}{
		"a guest":           {nil, channelID, false},
		"the bound caller":  {bearer(), channelID, true},
		"some other caller": {bearer(), userID, false},
	} {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{authenticateUser: func() (*schemas.UserPrincipal, error) {
				return &schemas.UserPrincipal{UserID: each.principal}, nil
			}}
			sent := accessRequest{operation: "getChannel", path: "/api/v1/channels/" + channelID, headers: each.headers}

			assertBound(t, servedAccess(t, sent, noRules(calls.CheckGetChannelInput), hooks), each.isTheirs)
		})
	}
}
