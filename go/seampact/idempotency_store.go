package seampact

import (
	"context"
	"log/slog"
	"time"
)

// IdempotencyStore keeps the claims and the replies of the app's idempotent operations.
//
// Complete and Abandon change only a claim that still has the same owner. Every claim expires, since a crash releases
// none.
//
// The context of a call outlives the client: a disconnect does not cancel it. It has a deadline of a few seconds, and
// only the store can honour it: a call that goes on past its context holds the request as long.
type IdempotencyStore interface {
	// Begin claims the key, atomically, or says why it cannot.
	Begin(ctx context.Context, claim IdempotencyClaim) (IdempotencyBegin, error)
	// Complete keeps the reply to replay. It also does when the claim has expired and no other owner holds the key.
	Complete(ctx context.Context, claim ClaimID, reply StoredResponse) error
	// Abandon frees the key. It may be called twice, and for a claim that was never recorded.
	Abandon(ctx context.Context, claim ClaimID) error
}

// ClaimID names one claim: the digest of the caller's key and a random token of the request that owns it.
type ClaimID struct{ Key, Owner string }

// IdempotencyClaim is what a request asks the store to record.
type IdempotencyClaim struct {
	ID ClaimID
	// Fingerprint is the digest of the request, which a retry has to match.
	Fingerprint string
	// Operation is the contract's id of the operation.
	Operation string
	// Lifetime is how long the store keeps the claim, then its reply.
	Lifetime time.Duration
}

// IdempotencyBegin is the store's answer to a claim.
type IdempotencyBegin struct {
	State IdempotencyState
	// Reply is the stored one, with IdempotencyReplay.
	Reply StoredResponse
}

// LogValue shows the state and the reply's status: slog's JSON handler does not ask the reply itself.
func (b IdempotencyBegin) LogValue() slog.Value {
	return slog.GroupValue(slog.Int("state", int(b.State)), slog.Any("reply", b.Reply))
}

// IdempotencyState is what a store found under a key. Its zero value is no answer.
type IdempotencyState int

// The answers of IdempotencyStore.Begin.
const (
	_ IdempotencyState = iota
	// IdempotencyStarted is a key the request now owns.
	IdempotencyStarted
	// IdempotencyRunning is a key another request owns, without a reply yet.
	IdempotencyRunning
	// IdempotencyMismatch is a key used for a request with another fingerprint.
	IdempotencyMismatch
	// IdempotencyReplay is a key with its reply.
	IdempotencyReplay
)
