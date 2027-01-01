package familytest_test

import (
	"context"
	"encoding/json/v2"
	"errors"
	"net/http"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

const (
	channelID   = "10000000-0000-4000-8000-000000000001"
	userID      = "30000000-0000-4000-8000-000000000001"
	taskID      = "20000000-0000-4000-8000-000000000001"
	channelPath = "/api/v1/channels/" + channelID
	tasksPath   = channelPath + "/tasks"
	purgePath   = tasksPath + "/" + taskID + "/purge"
)

var errStoreDown = errors.New("the store is down")

// scriptedHooks lets every caller in but where a test sets an answer, and keeps what each hook was asked with.
type scriptedHooks struct {
	appHooks

	asked []any

	authenticateStripe func() (*schemas.WebhookCaller, error)
	authenticateUser   func() (*schemas.UserPrincipal, error)
	resolveChannel     func() (*seampact.ResolvedScope, error)
	decideRoles        func() (seampact.Decision, error)
	// decideEffort answers for the restricted member alone.
	decideEffort     func() (seampact.Decision, error)
	decideThrottle   func() (seampact.Decision, error)
	decideRecentAuth func() (seampact.Decision, error)
}

func answered[T any](hooks *scriptedHooks, request any, scripted func() (T, error), otherwise T) (T, error) {
	hooks.asked = append(hooks.asked, request)

	if scripted != nil {
		return scripted()
	}

	return otherwise, nil
}

func (h *scriptedHooks) AuthenticateStripe(
	_ *http.Request, req calls.AuthenticateStripeRequest,
) (*schemas.WebhookCaller, error) {
	caller := &schemas.WebhookCaller{Account: "account-1", Kind: schemas.CallerKindVisitorVariant{}}

	return answered(h, req, h.authenticateStripe, caller)
}

func (h *scriptedHooks) AuthenticateUser(
	_ *http.Request, req calls.AuthenticateUserRequest,
) (*schemas.UserPrincipal, error) {
	return answered(h, req, h.authenticateUser, user())
}

func (h *scriptedHooks) ResolveChannel(
	_ *http.Request, req calls.ResolveChannelRequest,
) (*seampact.ResolvedScope, error) {
	return answered(h, req, h.resolveChannel, &seampact.ResolvedScope{ID: req.ID, Value: "the channel"})
}

func (h *scriptedHooks) DecideRightRoles(
	_ *http.Request, req calls.DecideRightRolesRequest,
) (seampact.Decision, error) {
	if strings.HasSuffix(req.Purpose.Pointer, effortPointer) {
		return answered(h, req, h.decideEffort, seampact.Allow)
	}

	return answered(h, req, h.decideRoles, seampact.Allow)
}

func (h *scriptedHooks) DecideRightTasksSeeEffort(
	_ *http.Request, req calls.DecideRightTasksSeeEffortRequest,
) (seampact.Decision, error) {
	return answered(h, req, h.decideEffort, seampact.Allow)
}

func (h *scriptedHooks) DecideRuleThrottle(
	_ *http.Request, req calls.DecideRuleThrottleRequest,
) (seampact.Decision, error) {
	return answered(h, req, h.decideThrottle, seampact.Allow)
}

func (h *scriptedHooks) DecideRuleRecentAuth(
	_ *http.Request, req calls.DecideRuleRecentAuthRequest,
) (seampact.Decision, error) {
	return answered(h, req, h.decideRecentAuth, seampact.Allow)
}

// hookName is what a hook decides, from the request it was asked with.
func hookName(t *testing.T, request any) string {
	t.Helper()

	switch asked := request.(type) {
	case calls.AuthenticateStripeRequest, calls.AuthenticateUserRequest:
		return "identity"
	case calls.ResolveChannelRequest:
		return "channel"
	case calls.DecideRightRolesRequest:
		if asked.Purpose != (seampact.Purpose{}) {
			return "roles for " + asked.Purpose.Pointer
		}

		return "roles"
	case calls.DecideRightTasksSeeEffortRequest:
		return "seeEffort for " + asked.Purpose.Pointer
	case calls.DecideRuleThrottleRequest:
		return "throttle"
	case calls.DecideRuleRecentAuthRequest:
		return "recentAuth"
	default:
		t.Fatalf("no hook is asked with a %T", request)

		return ""
	}
}

// askedWith is the one request of the type R among those the hooks were asked with.
func askedWith[R any](t *testing.T, hooks *scriptedHooks) R {
	t.Helper()

	var found []R

	for _, request := range hooks.asked {
		if asked, isAsked := request.(R); isAsked {
			found = append(found, asked)
		}
	}

	if len(found) != 1 {
		t.Fatalf("%d hooks are asked with a %T, want 1", len(found), *new(R))
	}

	return found[0]
}

func denies[T any](err error) func() (T, error) {
	return func() (T, error) {
		var none T

		return none, err
	}
}

type accessRequest struct {
	operation string
	path      string
	query     string
	headers   map[string]string
	body      string
}

// accessReply is the answer of Serve, with the access steps alone around the handler.
type accessReply[Input any] struct {
	response seampact.StoredResponse
	// input is nil for a request the steps stopped or answered with a stored reply.
	input *Input
	// unexpected are the errors reported to the app.
	unexpected []error
}

type accessSteps[Input any] func(c *http.Request, x *seampact.Exchange, hooks calls.Hooks) (Input, error)

func servedAccess[Input any](
	t *testing.T, sent accessRequest, access accessSteps[Input], hooks calls.Hooks,
) accessReply[Input] {
	t.Helper()

	return servedSteps(t, sent, func(c *http.Request, x *seampact.Exchange) (Input, *seampact.StoredResponse, error) {
		input, err := access(c, x, hooks)

		return input, nil, err
	})
}

// servedSteps is the answer of Serve, with steps around the handler. They give a stored reply to a retry.
func servedSteps[Input any](
	t *testing.T, sent accessRequest,
	steps func(c *http.Request, x *seampact.Exchange) (Input, *seampact.StoredResponse, error),
) accessReply[Input] {
	t.Helper()

	var admitted *Input

	response, unexpected := servedReply(t, sent, func(c *http.Request, x *seampact.Exchange) (seampact.StoredResponse, error) {
		input, replay, err := steps(c, x)
		if err != nil {
			return seampact.StoredResponse{}, err
		}

		if replay != nil {
			return *replay, nil
		}

		admitted = &input

		return seampact.StoredResponse{Status: http.StatusNoContent}, nil
	})

	return accessReply[Input]{response: response, input: admitted, unexpected: unexpected}
}

// servedRequestSteps are the steps Serve runs on one request.
type servedRequestSteps func(c *http.Request, x *seampact.Exchange) (seampact.StoredResponse, error)

// servedReply is the answer of Serve, and the errors reported to the app.
func servedReply(t *testing.T, sent accessRequest, steps servedRequestSteps) (seampact.StoredResponse, []error) {
	t.Helper()

	return servedReplyOf(t, calls.API(), generatedOperation(t, sent.operation), sent, steps)
}

// servedReplyOf is servedReply for the operation of any generated package.
func servedReplyOf(
	t *testing.T, api *seampact.API, operation *seampact.Operation, sent accessRequest, steps servedRequestSteps,
) (seampact.StoredResponse, []error) {
	t.Helper()

	var unexpected []error

	header := http.Header{}

	for name, value := range sent.headers {
		header.Set(name, value)
	}

	request := seampact.Request{
		Method:           operation.Method,
		ReceivedPath:     sent.path,
		RawQuery:         sent.query,
		Header:           header,
		ReportUnexpected: func(err error, _ seampact.Failure) { unexpected = append(unexpected, err) },
	}

	if sent.body != "" {
		header.Set("Content-Type", "application/json")

		request.ContentLength = int64(len(sent.body))
		request.Body = strings.NewReader(sent.body)
	}

	framework := (&http.Request{Method: operation.Method}).WithContext(t.Context())
	outcome := seampact.Serve(func() context.Context { return framework.Context() }, api, operation, request,
		func(x *seampact.Exchange) (seampact.StoredResponse, error) { return steps(framework, x) })

	return outcome.Response, unexpected
}

// ruledSteps are the steps of a request up to the app's own rules.
type ruledSteps[Input any] func(
	c *http.Request, x *seampact.Exchange, hooks calls.Hooks, store seampact.IdempotencyStore, rules calls.InputRules,
) (Input, *seampact.StoredResponse, error)

// withRules gives each request a store of its own: none is a retry, so none has a stored reply.
func withRules[Input any](check ruledSteps[Input], rules calls.InputRules) accessSteps[Input] {
	return func(c *http.Request, x *seampact.Exchange, hooks calls.Hooks) (Input, error) {
		input, _, err := check(c, x, hooks, &claimStore{}, rules)

		return input, err
	}
}

func noRules[Input any](check ruledSteps[Input]) accessSteps[Input] {
	return withRules(check, calls.InputRules{})
}

func bearer() map[string]string { return map[string]string{"Authorization": "Bearer token-1"} }

func assertAsked(t *testing.T, hooks *scriptedHooks, want ...string) {
	t.Helper()

	got := make([]string, 0, len(hooks.asked))

	for _, request := range hooks.asked {
		got = append(got, hookName(t, request))
	}

	if !slices.Equal(got, want) {
		t.Errorf("the hooks asked are %q, want %q", got, want)
	}
}

func assertLetIn[Input any](t *testing.T, reply accessReply[Input]) Input {
	t.Helper()

	if reply.input == nil {
		t.Fatalf("the caller is stopped with %d %s: %v", reply.response.Status, reply.response.Body, reply.unexpected)
	}

	return *reply.input
}

func assertStopped[Input any](t *testing.T, reply accessReply[Input], status int, code string) {
	t.Helper()

	if reply.input != nil {
		t.Errorf("the caller is let in as %+v", *reply.input)

		return
	}

	assertReplyCode(t, reply.response, status, code)

	wantReports := 0
	if status == http.StatusInternalServerError {
		wantReports = 1
	}

	if len(reply.unexpected) != wantReports {
		t.Errorf("the app gets the reports %v, want %d", reply.unexpected, wantReports)
	}
}

func TestADenialAnswersOnlyACodeOfItsOwnOperation(t *testing.T) {
	expired := func() *scriptedHooks {
		return &scriptedHooks{authenticateUser: denies[*schemas.UserPrincipal](calls.SessionExpiredError{})}
	}

	t.Run("the operation that declares it", func(t *testing.T) {
		sent := accessRequest{operation: "listChannels", path: "/api/v1/channels", headers: bearer()}

		reply := servedAccess(t, sent, calls.AccessListChannelsInput, expired())

		assertStopped(t, reply, http.StatusUnauthorized, "session.expired")
	})

	t.Run("an operation without it", func(t *testing.T) {
		sent := accessRequest{operation: "createTask", path: tasksPath, headers: bearer(), body: "{}"}

		reply := servedAccess(t, sent, calls.AccessCreateTaskInput, expired())

		assertStopped(t, reply, http.StatusInternalServerError, "api.internal")
	})
}

// user is the principal the hooks answer, unless a test scripts another one.
func user() *schemas.UserPrincipal { return &schemas.UserPrincipal{UserID: userID} }

func TestACallerIsKnownBeforeAnythingElseIsAsked(t *testing.T) {
	blank := map[string]string{"Authorization": "Bearer "}
	principals := map[string]struct {
		headers      map[string]string
		authenticate func() (*schemas.UserPrincipal, error)
		asked        []string
		status       int
		code         string
	}{
		"no credential": {status: http.StatusUnauthorized, code: "api.unauthenticated"},
		"a blank one":   {headers: blank, status: http.StatusUnauthorized, code: "api.unauthenticated"},
		"a denied one": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](calls.APIUnauthenticatedError{}),
			asked: []string{"identity"}, status: http.StatusUnauthorized, code: "api.unauthenticated",
		},
		"a denial with the code of a right": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](calls.APIForbiddenError{}),
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"a hook that fails": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](errStoreDown),
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"neither a principal nor an error": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](nil),
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"a principal and an error": {
			headers: bearer(),
			authenticate: func() (*schemas.UserPrincipal, error) {
				return user(), calls.APIUnauthenticatedError{}
			},
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"a principal off its schema": {
			headers:      bearer(),
			authenticate: func() (*schemas.UserPrincipal, error) { return &schemas.UserPrincipal{UserID: "root"}, nil },
			asked:        []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
	}

	for name, each := range principals {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{authenticateUser: each.authenticate}
			sent := accessRequest{operation: "createTask", path: tasksPath, headers: each.headers, body: "{}"}

			reply := servedAccess(t, sent, calls.AccessCreateTaskInput, hooks)

			assertStopped(t, reply, each.status, each.code)
			assertAsked(t, hooks, each.asked...)
		})
	}
}

func TestAnOperationOpenToGuestsKnowsWhoCalls(t *testing.T) {
	callers := map[string]struct {
		headers      map[string]string
		authenticate func() (*schemas.UserPrincipal, error)
		asked        []string
		want         *schemas.UserPrincipal
	}{
		"no credential": {asked: []string{"channel"}},
		"a blank one":   {headers: map[string]string{"Authorization": "Bearer "}, asked: []string{"channel"}},
		"a denied one": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](calls.APIUnauthenticatedError{}),
			asked: []string{"identity", "channel"},
		},
		// The operation declares no code of a refused credential: any code of the identity makes a guest.
		"one denied with the code of another operation": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](calls.SessionExpiredError{}),
			asked: []string{"identity", "channel"},
		},
		"an accepted one": {headers: bearer(), asked: []string{"identity", "channel"}, want: user()},
	}

	for name, each := range callers {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{authenticateUser: each.authenticate}
			sent := accessRequest{operation: "getChannel", path: channelPath, headers: each.headers}

			input := assertLetIn(t, servedAccess(t, sent, calls.AccessGetChannelInput, hooks))

			assertAsked(t, hooks, each.asked...)
			assertSamePrincipal(t, input.Principal, each.want)
			assertSamePrincipal(t, askedWith[calls.ResolveChannelRequest](t, hooks).Principal, each.want)
		})
	}
}

func TestAnOperationOpenToGuestsMayRefuseABadCredential(t *testing.T) {
	callers := map[string]struct {
		headers      map[string]string
		authenticate func() (*schemas.UserPrincipal, error)
		asked        []string
		want         *schemas.UserPrincipal
		// status is 0 for a caller who is let in.
		status int
		code   string
	}{
		"no credential":   {},
		"a blank one":     {headers: map[string]string{"Authorization": "Bearer "}},
		"an accepted one": {headers: bearer(), asked: []string{"identity"}, want: user()},
		"a denied one": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](calls.SessionExpiredError{}),
			asked: []string{"identity"}, status: http.StatusUnauthorized, code: "session.expired",
		},
		"a denial with the code of another operation": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](calls.APIUnauthenticatedError{}),
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"a hook that fails": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](errStoreDown),
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"neither a principal nor an error": {
			headers: bearer(), authenticate: denies[*schemas.UserPrincipal](nil),
			asked: []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
		"a principal off its schema": {
			headers:      bearer(),
			authenticate: func() (*schemas.UserPrincipal, error) { return &schemas.UserPrincipal{}, nil },
			asked:        []string{"identity"}, status: http.StatusInternalServerError, code: "api.internal",
		},
	}

	for name, each := range callers {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{authenticateUser: each.authenticate}
			sent := accessRequest{operation: "listChannels", path: "/api/v1/channels", headers: each.headers}

			reply := servedAccess(t, sent, calls.AccessListChannelsInput, hooks)

			assertAsked(t, hooks, each.asked...)

			if each.status != 0 {
				assertStopped(t, reply, each.status, each.code)

				return
			}

			assertSamePrincipal(t, assertLetIn(t, reply).Principal, each.want)
		})
	}
}

func assertSamePrincipal(t *testing.T, got, want *schemas.UserPrincipal) {
	t.Helper()

	if (got == nil) != (want == nil) || got != nil && *got != *want {
		t.Errorf("the principal is %#v, want %#v", got, want)
	}
}

func TestAFailingHookNeverMakesAGuest(t *testing.T) {
	failures := map[string]func() (*schemas.UserPrincipal, error){
		"an error of the app":              denies[*schemas.UserPrincipal](errStoreDown),
		"neither a principal nor an error": denies[*schemas.UserPrincipal](nil),
		"a principal and a denial": func() (*schemas.UserPrincipal, error) {
			return user(), calls.APIUnauthenticatedError{}
		},
		"a principal off its schema": func() (*schemas.UserPrincipal, error) { return &schemas.UserPrincipal{}, nil },
	}

	for name, authenticate := range failures {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{authenticateUser: authenticate}
			sent := accessRequest{operation: "getChannel", path: channelPath, headers: bearer()}

			reply := servedAccess(t, sent, calls.AccessGetChannelInput, hooks)

			assertStopped(t, reply, http.StatusInternalServerError, "api.internal")
			assertAsked(t, hooks, "identity")
		})
	}
}

func TestAScopeStopsTheRequestBeforeItsRequirements(t *testing.T) {
	scopes := map[string]struct {
		resolve func() (*seampact.ResolvedScope, error)
		status  int
		code    string
	}{
		"not found":                    {denies[*seampact.ResolvedScope](calls.APINotFoundError{}), http.StatusNotFound, "api.not_found"},
		"a code of another hook":       {denies[*seampact.ResolvedScope](calls.APIForbiddenError{}), http.StatusInternalServerError, "api.internal"},
		"a failure":                    {denies[*seampact.ResolvedScope](errStoreDown), http.StatusInternalServerError, "api.internal"},
		"neither a scope nor an error": {denies[*seampact.ResolvedScope](nil), http.StatusInternalServerError, "api.internal"},
	}

	for name, each := range scopes {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{resolveChannel: each.resolve}
			sent := accessRequest{operation: "createTask", path: tasksPath, headers: bearer(), body: "{}"}

			reply := servedAccess(t, sent, calls.AccessCreateTaskInput, hooks)

			assertStopped(t, reply, each.status, each.code)
			assertAsked(t, hooks, "identity", "channel")
		})
	}
}

func TestTheRequirementsAreAskedInTheirDeclaredOrder(t *testing.T) {
	throttled := denies[seampact.Decision](calls.APIRateLimitedError{Params: schemas.APIRateLimitedParams{RetryAfterMs: 1500}})
	forbidden := denies[seampact.Decision](calls.APIForbiddenError{})
	all := []string{"identity", "channel", "throttle", "roles"}
	decisions := map[string]struct {
		throttle func() (seampact.Decision, error)
		roles    func() (seampact.Decision, error)
		asked    []string
		status   int
		code     string
	}{
		"both deny":              {throttled, forbidden, all[:3], http.StatusTooManyRequests, "api.rate_limited"},
		"the right denies":       {nil, forbidden, all, http.StatusForbidden, "api.forbidden"},
		"the rule fails":         {denies[seampact.Decision](errStoreDown), nil, all[:3], http.StatusInternalServerError, "api.internal"},
		"the rule is undecided":  {denies[seampact.Decision](nil), nil, all[:3], http.StatusInternalServerError, "api.internal"},
		"the right is undecided": {nil, denies[seampact.Decision](nil), all, http.StatusInternalServerError, "api.internal"},
		"the right denies as the rule does": {
			nil, throttled, all, http.StatusInternalServerError, "api.internal",
		},
	}

	for name, each := range decisions {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{decideThrottle: each.throttle, decideRoles: each.roles}
			sent := accessRequest{operation: "createTask", path: tasksPath, headers: bearer(), body: "{}"}

			reply := servedAccess(t, sent, calls.AccessCreateTaskInput, hooks)

			assertStopped(t, reply, each.status, each.code)
			assertAsked(t, hooks, each.asked...)
		})
	}
}

func TestTheHooksAreAskedWithTheCheckedRequest(t *testing.T) {
	hooks := &scriptedHooks{}
	sent := accessRequest{operation: "createTask", path: tasksPath, headers: bearer(), body: "{}"}

	input := assertLetIn(t, servedAccess(t, sent, calls.AccessCreateTaskInput, hooks))

	assertAsked(t, hooks, "identity", "channel", "throttle", "roles")

	scope := seampact.ResolvedScope{ID: channelID, Value: "the channel"}
	if input.Principal != *user() || input.Scopes.Channel != scope {
		t.Errorf("the handler gets the principal %q and the scope %q", input.Principal.UserID, input.Scopes.Channel.ID)
	}

	credentials := askedWith[calls.AuthenticateUserRequest](t, hooks).Credentials
	if token, _ := credentials.Get("bearer"); token != "token-1" {
		t.Errorf("the identity is asked with the token %q", token)
	}

	channel := askedWith[calls.ResolveChannelRequest](t, hooks)
	if channel.Operation != calls.OperationIDCreateTask || channel.ID != channelID {
		t.Errorf("the channel is asked for %q in %q", channel.ID, channel.Operation)
	}

	assertSamePrincipal(t, channel.Principal, user())

	roles := askedWith[calls.DecideRightRolesRequest](t, hooks)
	if !slices.Equal(roles.Params.Allowed, []schemas.Role{schemas.RoleOwner, schemas.RoleEditor}) ||
		roles.Principal != *user() || roles.Channel != scope {
		t.Errorf("the right is asked with the roles %q", roles.Params.Allowed)
	}
}

func TestAThrottleKeyIsThatOfItsCaller(t *testing.T) {
	bucketOf := func(id string) seampact.ThrottleBucket {
		hooks := &scriptedHooks{
			authenticateUser: func() (*schemas.UserPrincipal, error) { return &schemas.UserPrincipal{UserID: id}, nil },
		}
		sent := accessRequest{operation: "createTask", path: tasksPath, headers: bearer(), body: "{}"}

		assertLetIn(t, servedAccess(t, sent, calls.AccessCreateTaskInput, hooks))

		return askedWith[calls.DecideRuleThrottleRequest](t, hooks).Bucket
	}

	first, again, other := bucketOf(userID), bucketOf(userID), bucketOf(taskID)

	if first.Key == "" || first != again || first.Key == other.Key {
		t.Errorf("the keys are %q, %q and %q for another caller", first.Key, again.Key, other.Key)
	}

	if first.ID != "write" || first.Limit != 60 || first.Window != time.Minute {
		t.Errorf("the bucket %q allows %d in %s", first.ID, first.Limit, first.Window)
	}
}

func TestASignedCallerIsToldFromTheRawBody(t *testing.T) {
	// The spaces are what a parsed body loses.
	const body = `{ "event":  "paid" }`

	sent := accessRequest{operation: "payments", path: "/api/v1/hooks/payments", body: body}

	t.Run("accepted", func(t *testing.T) {
		hooks := &scriptedHooks{}

		input := assertLetIn(t, servedAccess(t, sent, calls.AccessPaymentsInput, hooks))

		if signed := askedWith[calls.AuthenticateStripeRequest](t, hooks).RawBody; string(signed) != body {
			t.Errorf("the signature is checked on %q, want %q", signed, body)
		}

		if input.Principal.Account != "account-1" {
			t.Errorf("the handler gets the account %q", input.Principal.Account)
		}
	})

	for name, each := range map[string]struct {
		authenticate func() (*schemas.WebhookCaller, error)
		status       int
		code         string
	}{
		"denied": {
			denies[*schemas.WebhookCaller](calls.APIUnauthenticatedError{}),
			http.StatusUnauthorized, "api.unauthenticated",
		},
		"failed":    {denies[*schemas.WebhookCaller](errStoreDown), http.StatusInternalServerError, "api.internal"},
		"no caller": {denies[*schemas.WebhookCaller](nil), http.StatusInternalServerError, "api.internal"},
	} {
		t.Run(name, func(t *testing.T) {
			reply := servedAccess(t, sent, calls.AccessPaymentsInput, &scriptedHooks{authenticateStripe: each.authenticate})

			assertStopped(t, reply, each.status, each.code)
		})
	}
}

func assertIssues(t *testing.T, reply seampact.StoredResponse, pointers ...string) {
	t.Helper()

	var body struct {
		Issues []struct {
			Pointer string `json:"pointer"`
		} `json:"issues"`
	}

	if err := json.Unmarshal(reply.Body, &body); err != nil {
		t.Fatalf("the body %q is not JSON: %v", reply.Body, err)
	}

	got := make([]string, 0, len(body.Issues))

	for _, issue := range body.Issues {
		got = append(got, issue.Pointer)
	}

	if !slices.Equal(got, pointers) {
		t.Errorf("the issues are at %q, want %q", got, pointers)
	}
}

// The body is wrong too, which only a caller who may write is told.
func TestABadPathValueIsAnsweredBeforeItsScopeIsAsked(t *testing.T) {
	hooks := &scriptedHooks{}
	sent := accessRequest{operation: "createTask", path: "/api/v1/channels/general/tasks", headers: bearer(), body: "{}"}

	reply := servedAccess(t, sent, calls.AccessCreateTaskInput, hooks)

	assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
	assertIssues(t, reply.response, "/channelId")
	assertAsked(t, hooks, "identity")
}

func TestABadSubjectIsAnsweredBeforeItsRightIsAsked(t *testing.T) {
	hooks := &scriptedHooks{}
	sent := accessRequest{operation: "updateTask", path: tasksPath + "/first", headers: bearer(), body: "{}"}

	reply := servedAccess(t, sent, calls.AccessUpdateTaskInput, hooks)

	assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
	assertIssues(t, reply.response, "/taskId")
	assertAsked(t, hooks, "identity", "channel")
}

func TestAProofIsCheckedBeforeItsRuleIsAsked(t *testing.T) {
	purge := func(hooks *scriptedHooks, body string) accessReply[calls.PurgeTaskInput] {
		sent := accessRequest{operation: "purgeTask", path: purgePath, headers: bearer(), body: body}

		return servedAccess(t, sent, calls.AccessPurgeTaskInput, hooks)
	}

	for name, body := range map[string]string{
		"missing": `{}`, "empty": `{"reauthToken":""}`, "of another type": `{"reauthToken":1}`,
	} {
		t.Run(name, func(t *testing.T) {
			hooks := &scriptedHooks{}

			reply := purge(hooks, body)

			assertStopped(t, reply, http.StatusBadRequest, "api.schema_invalid")
			assertIssues(t, reply.response, "/reauthToken")
			assertAsked(t, hooks, "identity", "channel")
		})
	}

	t.Run("refused", func(t *testing.T) {
		hooks := &scriptedHooks{decideRecentAuth: denies[seampact.Decision](calls.APIReauthenticationRequiredError{})}

		reply := purge(hooks, `{"reauthToken":"token-2"}`)

		if reply.input != nil || len(reply.unexpected) != 0 || !strings.Contains(string(reply.response.Body), "api.reauthentication_required") {
			t.Errorf("got %d %s, %v", reply.response.Status, reply.response.Body, reply.unexpected)
		}
	})

	t.Run("accepted", func(t *testing.T) {
		hooks := &scriptedHooks{}

		assertLetIn(t, purge(hooks, `{"reauthToken":"token-2"}`))
		assertAsked(t, hooks, "identity", "channel", "recentAuth")

		asked := askedWith[calls.DecideRuleRecentAuthRequest](t, hooks)
		if asked.Proof != "token-2" || asked.Params.Intent != schemas.ReauthIntentPurgeTask {
			t.Errorf("the rule is asked with the proof %q for %q", asked.Proof, asked.Params.Intent)
		}
	})
}
