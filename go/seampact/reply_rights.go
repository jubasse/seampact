package seampact

import "context"

// ReplyRights gives the hooks asked of a reply a context the client cannot end. The handler has succeeded by then: a
// hook stopped by a disconnect would release the idempotency key, and the retry would write twice. For generated code.
type ReplyRights struct {
	redacted

	exchange *Exchange
	set      func(ctx context.Context)
	// handled is the context the handler ran in.
	handled context.Context
	// base holds the values of the next question: what the hooks left in the framework's request.
	base   context.Context
	asked  context.Context
	cancel context.CancelFunc
}

// ReplyRights starts the questions asked of a reply; set replaces the context of the framework's request.
func (x *Exchange) ReplyRights(set func(ctx context.Context)) *ReplyRights {
	handled := x.Context()

	return &ReplyRights{exchange: x, set: set, handled: handled, base: handled, cancel: func() {}}
}

// Next comes before each question, which has the deadline of a call to an idempotency store for itself.
func (r *ReplyRights) Next() {
	r.cancel()

	// A hook may have put a value in the context. One it left as it was is not wrapped again.
	if current := r.exchange.Context(); current != r.asked {
		r.base = current
	}

	r.asked, r.cancel = context.WithTimeout(context.WithoutCancel(r.base), storeCallTimeout)
	r.set(r.asked)
}

// End gives the framework's request the context of the handler back, for the middleware around the operation.
func (r *ReplyRights) End() {
	r.cancel()
	r.set(r.handled)
}
