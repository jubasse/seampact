package seampact

import (
	"errors"
	"fmt"
)

// RefusalRole is why a request is refused outside the hooks and the handler, as the contract names it. For generated code.
type RefusalRole string

const (
	// RefusalNotFound is a record that does not exist.
	RefusalNotFound RefusalRole = "notFound"
	// RefusalPayloadTooLarge is a body over the contract's limit. Its parameters may read limitBytes.
	RefusalPayloadTooLarge RefusalRole = "payloadTooLarge"
	// RefusalUnsupportedMediaType is a media type, a charset or a content coding the operation does not read.
	RefusalUnsupportedMediaType RefusalRole = "unsupportedMediaType"
	// RefusalUnauthenticated is a request without the credentials the operation requires.
	RefusalUnauthenticated RefusalRole = "unauthenticated"
	// RefusalForbidden is a 403 of the app's middleware, or of a right the caller lacks. Its parameters may read pointer,
	// which only a restricted member of the body has.
	RefusalForbidden RefusalRole = "forbidden"
	// RefusalRateLimited is a 429 of the app's middleware. Its parameters may read retryAfterMs, which has no value
	// when the middleware gives no Retry-After.
	RefusalRateLimited RefusalRole = "rateLimited"
	// RefusalCSRFInvalid is a write whose only credential is a cookie, without its CSRF value.
	RefusalCSRFInvalid RefusalRole = "csrfInvalid"
	// RefusalSchemaInvalid is a request that breaks its schemas. Its parameters may read issues, each with in, pointer
	// and rule.
	RefusalSchemaInvalid RefusalRole = "schemaInvalid"
	// RefusalPreconditionRequired is a write without the version it read.
	RefusalPreconditionRequired RefusalRole = "preconditionRequired"
	// RefusalPreconditionFailed is a write whose entity tag can match no version.
	RefusalPreconditionFailed RefusalRole = "preconditionFailed"
	// RefusalIdempotencyInProgress is an idempotency key whose first request still runs.
	RefusalIdempotencyInProgress RefusalRole = "idempotencyInProgress"
	// RefusalIdempotencyKeyReused is an idempotency key of a different request.
	RefusalIdempotencyKeyReused RefusalRole = "idempotencyKeyReused"
)

// RefusalContract is the code an operation answers a refusal with. For generated code.
type RefusalContract struct {
	Role  RefusalRole
	Error *ErrorContract
	// Params writes the code's parameters, nil for none.
	Params Template
}

func (c RefusalContract) data(slots []member) errorData {
	if c.Params == nil {
		return errorData{}
	}

	params := renderBody(c.Params, templateScope{slots: slots})

	return errorData{params: &params}
}

// refusedError ends a request the boundary refuses after step 1.
type refusedError struct {
	redacted

	role RefusalRole
	// slots are what the parameters of the role's code may read.
	slots []member
}

func (e *refusedError) Error() string { return fmt.Sprintf("the request is refused as %s", e.role) }

// refusal is the error of a request that breaks its schemas.
func (i *Issues) refusal() *refusedError {
	return &refusedError{role: RefusalSchemaInvalid, slots: []member{{name: "issues", value: i.value()}}}
}

// refusalOf is false for an error that is not a refusal of the boundary.
func refusalOf(err error) (*refusedError, bool) {
	if errors.Is(err, errUnsupportedMedia) {
		return &refusedError{role: RefusalUnsupportedMediaType}, true
	}

	if tooLarge, isTooLarge := errors.AsType[payloadTooLargeError](err); isTooLarge {
		limit := integerValue(tooLarge.limitBytes)

		return &refusedError{role: RefusalPayloadTooLarge, slots: []member{{name: "limitBytes", value: limit}}}, true
	}

	if malformed, isMalformed := errors.AsType[*malformedError](err); isMalformed {
		var issues Issues

		issues.add(malformed.issue)

		return issues.refusal(), true
	}

	return errors.AsType[*refusedError](err)
}
