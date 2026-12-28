package seampact

import (
	"context"
	"fmt"
)

// Exchange is one request on its way through the check order, as the generated steps of its operation read it. It
// serves one goroutine, and prints as [redacted]. For generated code.
type Exchange struct {
	redacted

	context   func() context.Context
	api       *API
	operation *Operation
	request   Request
	decoded   decodedRequest
	// entityTagVersion is nil until SentVersion reads one.
	entityTagVersion *string
	// claim is nil while the request owns no idempotency key.
	claim *runningClaim
}

// Context is the one the framework's request holds now, so what a hook puts there reaches the next step.
func (x *Exchange) Context() context.Context { return x.context() }

// Credentials are those of an operation that also serves an anonymous caller: false when the request carries none.
// The error refuses a write whose only credential is a cookie, without its CSRF header.
func (x *Exchange) Credentials(identity IdentityContract) (Credentials, bool, error) {
	return identity.credentials(x.request.Header)
}

// RequiredCredentials are those of an operation without anonymous callers. The error refuses a request that carries
// none, or the one Credentials refuses.
func (x *Exchange) RequiredCredentials(identity IdentityContract) (Credentials, error) {
	return identity.requiredCredentials(x.request.Header)
}

// RawBody is what a signature covers: the decompressed bytes, when the contract keeps them.
func (x *Exchange) RawBody() []byte { return x.decoded.rawBody }

// ThrottleKey is the key, of fixed size, of a throttle bucket for the values the contract keys it on.
func (x *Exchange) ThrottleKey(bucket string, values ...any) (string, error) {
	keyedOn := make([]jsonValue, 0, len(values))

	for _, value := range values {
		read, err := jsonValueOf(value)
		if err != nil {
			return "", fmt.Errorf("the key of the throttle bucket %q: %w", bucket, err)
		}

		keyedOn = append(keyedOn, read)
	}

	return throttleKey(x.api.ID, bucket, keyedOn), nil
}

// Path starts the check of the path parameters.
func (x *Exchange) Path(issues *Issues) ObjectCursor {
	return ObjectCursor{at: &Cursor{value: &x.decoded.path, in: InPath, issues: issues}}
}

// Query starts the check of the query, with the members the contract does not name.
func (x *Exchange) Query(issues *Issues) ObjectCursor {
	return ObjectCursor{at: &Cursor{value: &x.decoded.query, in: InQuery, issues: issues}}
}

// Headers starts the check of the declared headers, by their lower-case names.
func (x *Exchange) Headers(issues *Issues) ObjectCursor {
	return ObjectCursor{at: &Cursor{value: &x.decoded.headers, in: InHeader, issues: issues}}
}

// OptionalBody starts the check of the body; it is false for a request without one.
func (x *Exchange) OptionalBody(issues *Issues) (Cursor, bool) {
	if x.decoded.body == nil {
		return Cursor{}, false
	}

	return Cursor{value: x.decoded.body, in: InBody, issues: issues}, true
}

// RequiredBody starts the check of the body and refuses its absence.
func (x *Exchange) RequiredBody(issues *Issues) (Cursor, bool) {
	body, isSent := x.OptionalBody(issues)
	if !isSent {
		issues.add(issue{In: InBody, Rule: ruleRequired})
	}

	return body, isSent
}

// Invalid is the error of a request with issues.
func (x *Exchange) Invalid(issues *Issues) error { return issues.refusal() }

// Reply encodes the handler's result under the contract of its status.
func (x *Exchange) Reply(result Reply) (StoredResponse, error) {
	return x.operation.response(result, x.request)
}
