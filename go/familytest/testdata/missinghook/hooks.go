// Package missinghook is an app that forgot the hook ResolveChannel: it must not compile.
package missinghook

import (
	"net/http"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
	"github.com/jubasse/seampact/go/familytest/generated/calls/schemas"
	"github.com/jubasse/seampact/go/seampact"
)

type hooks struct{}

var _ calls.Hooks = hooks{}

func (hooks) AuthenticateStripe(*http.Request, calls.AuthenticateStripeRequest) (*schemas.WebhookCaller, error) {
	return nil, nil
}

func (hooks) AuthenticateUser(*http.Request, calls.AuthenticateUserRequest) (*schemas.UserPrincipal, error) {
	return nil, nil
}

func (hooks) DecideRightPreferencesDigest(*http.Request, calls.DecideRightPreferencesDigestRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRightRoles(*http.Request, calls.DecideRightRolesRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRightTasksRead(*http.Request, calls.DecideRightTasksReadRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRightTasksSeeEffort(*http.Request, calls.DecideRightTasksSeeEffortRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRightTasksSeeState(*http.Request, calls.DecideRightTasksSeeStateRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRightTasksUpdate(*http.Request, calls.DecideRightTasksUpdateRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRuleRecentAuth(*http.Request, calls.DecideRuleRecentAuthRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}

func (hooks) DecideRuleThrottle(*http.Request, calls.DecideRuleThrottleRequest) (seampact.Decision, error) {
	return seampact.Allow, nil
}
