package familytest_test

import (
	"bytes"
	"fmt"
	"log/slog"
	"net/http"
	"os/exec"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

// appHooks answers the hooks as an app does, in a framework whose context is the request.
type appHooks struct{}

var _ calls.Hooks = appHooks{}

func (appHooks) AuthenticateStripe(
	_ *http.Request, _ calls.AuthenticateStripeRequest,
) (*schemas.WebhookCaller, error) {
	return nil, errNotServed
}

func (appHooks) AuthenticateUser(*http.Request, calls.AuthenticateUserRequest) (*schemas.UserPrincipal, error) {
	return nil, errNotServed
}

func (appHooks) DecideRightPreferencesDigest(
	*http.Request, calls.DecideRightPreferencesDigestRequest,
) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (appHooks) DecideRightRoles(*http.Request, calls.DecideRightRolesRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (appHooks) DecideRightTasksRead(*http.Request, calls.DecideRightTasksReadRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (appHooks) DecideRightTasksSeeState(
	*http.Request, calls.DecideRightTasksSeeStateRequest,
) (seampact.Decision, error) {
	return seampact.Allow, nil
}

// DecideRightTasksSeeEffort is always asked of a task.
func (appHooks) DecideRightTasksSeeEffort(
	_ *http.Request, req calls.DecideRightTasksSeeEffortRequest,
) (seampact.Decision, error) {
	if req.SubjectID == "" {
		return seampact.Undecided, errNotServed
	}

	return seampact.Allow, nil
}

func (appHooks) DecideRightTasksUpdate(
	*http.Request, calls.DecideRightTasksUpdateRequest,
) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (appHooks) DecideRuleRecentAuth(*http.Request, calls.DecideRuleRecentAuthRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (appHooks) DecideRuleThrottle(*http.Request, calls.DecideRuleThrottleRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

// ResolveChannel lets a guest in: its operations include one that takes no credentials.
func (appHooks) ResolveChannel(_ *http.Request, req calls.ResolveChannelRequest) (*seampact.ResolvedScope, error) {
	if req.Principal == nil {
		return &seampact.ResolvedScope{ID: req.ID}, nil
	}

	return &seampact.ResolvedScope{ID: req.ID, Value: req.Principal}, nil
}

func TestHookRequestsPrintNoSecret(t *testing.T) {
	const secret = "s3cret"

	principal := schemas.UserPrincipal{UserID: secret}
	scope := seampact.ResolvedScope{ID: secret, Value: secret}
	requests := map[string]any{
		"raw body":    calls.AuthenticateStripeRequest{RawBody: []byte(secret)},
		"credentials": calls.AuthenticateUserRequest{Credentials: seampact.NewCredentials(map[string]string{"bearer": secret})},
		"right":       calls.DecideRightRolesRequest{Principal: principal, Channel: scope},
		"proof":       calls.DecideRuleRecentAuthRequest{Principal: principal, Proof: secret, Channel: scope},
		"guest":       calls.ResolveChannelRequest{Principal: &principal},
	}

	for name, request := range requests {
		var logged bytes.Buffer

		slog.New(slog.NewJSONHandler(&logged, nil)).Info("asked", "request", request)

		for _, text := range []string{fmt.Sprintf("%v %+v %#v", request, request, request), logged.String()} {
			if strings.Contains(text, secret) || !strings.Contains(text, "[redacted]") {
				t.Errorf("the request with the %s shows it: %s", name, text)
			}
		}
	}
}

func TestAMissingHookDoesNotCompile(t *testing.T) {
	output, err := exec.CommandContext(t.Context(), "go", "build", "./testdata/missinghook").CombinedOutput()
	if err == nil {
		t.Fatal("an app without a hook compiles")
	}

	if !strings.Contains(string(output), "missing method ResolveChannel") {
		t.Errorf("the compiler does not name the hook: %s", output)
	}
}
