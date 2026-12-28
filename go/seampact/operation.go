package seampact

import (
	"fmt"
	"slices"
)

// API is what the contract says of an api. For generated code.
type API struct {
	// ID is the contract's id of the api.
	ID string
	// BasePaths are the prefixes of its paths, as /v1.
	BasePaths []string
	// FrameworkRoutes are the entries that allow app routes outside the contract.
	FrameworkRoutes []FrameworkRoute
	// FrameworkRouteCheck is which app routes have to be allowed.
	FrameworkRouteCheck FrameworkRouteCheck
	ErrorFormat         *ErrorFormat
	// InternalError is the code of an unexpected error.
	InternalError *ErrorContract
	// NotFound is the code of a path no operation has, nil when the contract declares none.
	NotFound *ErrorContract
	// Operations are in the order a path is matched: a text of a template before a parameter at the same place.
	Operations []*Operation
}

// Operation is what the contract says of an operation. For generated code.
type Operation struct {
	// ID is the contract's id of the operation.
	ID     string
	Method string
	// Request is what step 1 of the check order reads.
	Request RequestContract
	// ErrorFormat is the api's, unless the operation has its own.
	ErrorFormat *ErrorFormat
	// Errors are the codes its handler and its hooks may answer.
	Errors []*ErrorContract
	// Refusals are the codes of what the boundary refuses by itself.
	Refusals []RefusalContract
	// VersionHeader is nil for an operation that reads no version from a header.
	VersionHeader *VersionHeader
	// Idempotency is nil for an operation whose retries run again.
	Idempotency *IdempotencyContract
	// Responses are its successes, one per status. A 304 is derived, never listed.
	Responses []ResponseContract
}

// response encodes a handler's result under the contract of its status. Its error is an unexpected one.
func (o *Operation) response(result Reply, request Request) (StoredResponse, error) {
	position := slices.IndexFunc(o.Responses, func(each ResponseContract) bool { return each.Status == result.Status })
	if position < 0 {
		return StoredResponse{}, fmt.Errorf("operation %q answered the status %d, which it does not declare", o.ID, result.Status)
	}

	return o.Responses[position].reply(result, request)
}
