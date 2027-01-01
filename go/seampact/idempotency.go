package seampact

import (
	"context"
	"crypto/rand"
	"fmt"
	"net/http"
	"slices"
	"strings"
	"time"
)

// storeCallTimeout is the deadline each call of an idempotency store is given, since no disconnect ends it, and each
// question asked of a reply. A store or a hook that ignores its context is waited for.
const storeCallTimeout = 5 * time.Second

const (
	idempotencyStoreName = "the idempotency store"
	noStoreDirective     = "no-store"
	claimKeptAdvice      = "a retry with the same key is refused as in progress until the claim expires; check the store's backend"
)

// IdempotencyContract is what the contract says of an operation whose retries are safe. For generated code.
type IdempotencyContract struct {
	// Path is the declared path, with its {name} parameters.
	Path string
	// KeyHeader is the declared header that holds the client's key, in lower case.
	KeyHeader string
	// ReplayHeader marks a replayed success.
	ReplayHeader string
	// CountedHeaders are the declared headers that tell two requests apart, in lower case. A credential is never one.
	CountedHeaders []string
	// Lifetime is how long a key is remembered.
	Lifetime time.Duration
}

// Caller is the authenticated caller of a request, so the keys of two callers never meet. Its zero value is an
// anonymous one, also on an operation that authenticates some of its callers. For generated code.
type Caller struct {
	redacted

	// Identity is the contract's id of the identity.
	Identity string
	// Principal is the one its hook returned, once checked.
	Principal any
}

// runningClaim is a key this request owns, or may own while the store records it.
type runningClaim struct {
	store   IdempotencyStore
	id      ClaimID
	context context.Context
}

// Claim takes the client's key for a request whose input is valid, before the app's input rules and the handler. It is
// true with the reply of the first request with this key, to answer as it is. Without a key from the client it records
// nothing. Serve then keeps the reply or releases the key. For generated code.
func (x *Exchange) Claim(store IdempotencyStore, caller Caller) (StoredResponse, bool, error) {
	contract := x.operation.Idempotency
	if contract == nil {
		return StoredResponse{}, false, fmt.Errorf("operation %q is not idempotent in its contract", x.operation.ID)
	}

	clientKey, isSent, err := x.clientKey(contract)
	if err != nil || !isSent {
		return StoredResponse{}, false, err
	}

	claim, err := x.newClaim(contract, clientKey, caller)
	if err != nil {
		return StoredResponse{}, false, err
	}

	// Before the call: a store that fails may have recorded the claim, and Serve releases it after any 500.
	x.claim = &runningClaim{store: store, id: claim.ID, context: context.WithoutCancel(x.Context())}

	var begin IdempotencyBegin

	err = x.claim.call(func(ctx context.Context) error {
		answer, beginErr := store.Begin(ctx, claim)
		begin = answer

		return beginErr
	})
	if err != nil {
		return StoredResponse{}, false, err
	}

	return x.answerBegin(contract, begin)
}

func (x *Exchange) answerBegin(contract *IdempotencyContract, begin IdempotencyBegin) (StoredResponse, bool, error) {
	switch begin.State {
	case IdempotencyStarted:
		return StoredResponse{}, false, nil
	case IdempotencyRunning:
		x.claim = nil

		return StoredResponse{}, false, &refusedError{role: RefusalIdempotencyInProgress}
	case IdempotencyMismatch:
		x.claim = nil

		return StoredResponse{}, false, &refusedError{role: RefusalIdempotencyKeyReused}
	case IdempotencyReplay:
		x.claim = nil

		return contract.replay(begin.Reply)
	default:
		return StoredResponse{}, false, &appCallError{idempotencyStoreName, fmt.Errorf("its Begin returned the unknown state %d", begin.State)}
	}
}

// clientKey fails for a contract that does not declare the header as one text: taken for a request without a key, every
// retry would run again.
func (x *Exchange) clientKey(contract *IdempotencyContract) (string, bool, error) {
	isKeyText := func(header Parameter) bool { return header == Parameter{Name: contract.KeyHeader} }

	if !slices.ContainsFunc(x.operation.Request.Headers, isKeyText) {
		return "", false, fmt.Errorf(
			"operation %q does not declare its idempotency key header %q as a text; run seampact generate again",
			x.operation.ID, contract.KeyHeader,
		)
	}

	key, isSent := findMember(x.decoded.headers.members, contract.KeyHeader)

	return key.text, isSent, nil
}

func (x *Exchange) newClaim(contract *IdempotencyContract, clientKey string, caller Caller) (IdempotencyClaim, error) {
	parts := idempotencyKeyParts{api: x.api.ID, operation: x.operation.ID, identity: caller.Identity, clientKey: clientKey}

	if caller.Identity != "" {
		principal, err := jsonValueOf(caller.Principal)
		if err != nil {
			return IdempotencyClaim{}, &hookError{cause: fmt.Errorf("the principal of the identity %q is not JSON: %w", caller.Identity, err)}
		}

		if principal.kind == kindNull {
			return IdempotencyClaim{}, &hookError{cause: fmt.Errorf(
				"the identity %q has no principal, so its callers would share their keys; claim for the zero Caller when the caller is anonymous",
				caller.Identity,
			)}
		}

		parts.principal = &principal
	}

	return IdempotencyClaim{
		ID:          ClaimID{Key: parts.digest(), Owner: rand.Text()},
		Fingerprint: requestFingerprint(x.operation.Method, contract.Path, x.handedRequest(), contract.CountedHeaders),
		Operation:   x.operation.ID,
		Lifetime:    contract.Lifetime,
	}, nil
}

// replay marks a success only, as on every seampact server.
func (c IdempotencyContract) replay(stored StoredResponse) (StoredResponse, bool, error) {
	if stored.Status < http.StatusOK || stored.Status >= http.StatusInternalServerError {
		return StoredResponse{}, false, &appCallError{idempotencyStoreName, fmt.Errorf("the stored reply has the status %d", stored.Status)}
	}

	// The store may keep the header it returned.
	header := http.Header{}
	for name, values := range stored.Header {
		header[name] = slices.Clone(values)
	}

	header.Del(c.ReplayHeader)

	if stored.Status < http.StatusBadRequest {
		header.Set(c.ReplayHeader, "true")
	}

	return StoredResponse{Status: stored.Status, Header: header, Body: stored.Body}, true, nil
}

// settleClaim ends the claim with the reply that goes out, before it does. A store that fails is reported, and the reply
// goes out all the same.
func (x *Exchange) settleClaim(reply StoredResponse) {
	claim := x.claim
	if claim == nil {
		return
	}

	if !isKeptForReplay(reply) {
		x.releaseClaim()

		return
	}

	// Once the reply is kept, or may be, the claim is never released: a retry would run the handler again.
	x.claim = nil

	// The middleware may change the header it is given.
	stored := StoredResponse{Status: reply.Status, Header: reply.Header.Clone(), Body: reply.Body}

	x.reportStoreFailure(claim, claim.call(func(ctx context.Context) error {
		return claim.store.Complete(ctx, claim.id, stored)
	}))
}

// releaseClaim frees the key, so that a retry runs. It does nothing without a claim.
func (x *Exchange) releaseClaim() {
	claim := x.claim
	if claim == nil {
		return
	}

	x.claim = nil

	x.reportStoreFailure(claim, claim.call(func(ctx context.Context) error {
		return claim.store.Abandon(ctx, claim.id)
	}))
}

func (x *Exchange) reportStoreFailure(claim *runningClaim, err error) {
	if err == nil {
		return
	}

	x.request.Report(claim.context, fmt.Errorf("%w; %s", err, claimKeptAdvice), Failure{API: x.api.ID, Operation: x.operation.ID})
}

// call runs one call of the store to its end, whatever becomes of the client. A panic is an error.
func (c *runningClaim) call(run func(ctx context.Context) error) (err error) {
	ctx, cancel := context.WithTimeout(c.context, storeCallTimeout)
	defer cancel()

	defer func() {
		if panicked := recover(); panicked != nil {
			err = &appCallError{idempotencyStoreName, panicError(panicked)}
		}
	}()

	if storeErr := run(ctx); storeErr != nil {
		return &appCallError{idempotencyStoreName, storeErr}
	}

	return nil
}

// isKeptForReplay also keeps a success marked no-store: without it, a retry would write twice.
func isKeptForReplay(reply StoredResponse) bool {
	if reply.Status < http.StatusBadRequest {
		return true
	}

	return reply.Status < http.StatusInternalServerError && !saysNoStore(reply.Header)
}

func saysNoStore(header http.Header) bool {
	for _, value := range header.Values("Cache-Control") {
		for directive := range strings.SplitSeq(value, ",") {
			if strings.EqualFold(strings.TrimSpace(directive), noStoreDirective) {
				return true
			}
		}
	}

	return false
}
