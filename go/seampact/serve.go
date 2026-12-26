package seampact

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"runtime/debug"
)

// Outcome is what an adapter does with a request.
type Outcome struct {
	// Response is the reply to write, once. With Abort it is the api's 500, for a framework that cannot cut a
	// connection.
	Response StoredResponse
	// Abort asks to cut the connection: a hook or the handler panicked with http.ErrAbortHandler.
	Abort bool
}

// Serve runs an operation in the check order: it decodes the request, then runs the generated steps. It never writes
// and never panics. The context is asked again before each step, since a hook may replace the one of the framework's
// request. For adapters.
func Serve(
	current func() context.Context, api *API, operation *Operation, request Request,
	steps func(x *Exchange) (StoredResponse, error),
) (outcome Outcome) {
	// The one the request came in with: a hook may cancel the context it leaves, and hides no error so.
	received := current()
	failure := Failure{API: api.ID, Operation: operation.ID}

	defer func() {
		if panicked := recover(); panicked != nil {
			failure.Stack = debug.Stack()
			isAbort := panicked == any(http.ErrAbortHandler)

			if !isAbort {
				request.Report(received, panicError(panicked), failure)
			}

			outcome = Outcome{Response: api.internalError(operation), Abort: isAbort}
		}
	}()

	x := &Exchange{context: current, api: api, operation: operation, request: request}

	// For a panic, or a goroutine that ends itself. It runs before the recover above.
	defer x.releaseClaim()

	response, err := x.run(steps)
	if err == nil {
		x.settleClaim(response)

		return Outcome{Response: response}
	}

	if errors.Is(err, errNotGzip) {
		slog.WarnContext(received, "seampact: "+errNotGzip.Error(), "api", api.ID, "operation", operation.ID)
	}

	failed := api.failure(operation, err)
	if failed.unexpected != nil && !isClientGone(received, failed.unexpected) {
		request.Report(received, failed.unexpected, failure)
	}

	// A refusal of the app's input rules is never replayed: a corrected retry has the same key.
	if _, isRefusal := refusalOf(err); isRefusal {
		x.releaseClaim()
	} else {
		x.settleClaim(failed.reply)
	}

	return Outcome{Response: failed.reply}
}

// RefuseUnchecked answers in place of Serve until the api's Check has passed: the api's 500, before the body is read.
// For adapters.
func RefuseUnchecked(ctx context.Context, api *API, operation *Operation, request Request) Outcome {
	request.Report(ctx, fmt.Errorf(
		"the api %q answers no request before its Check has passed: call Check once every route is added, and stop the app on its error",
		api.ID,
	), Failure{API: api.ID, Operation: operation.ID})

	return Outcome{Response: api.internalError(operation)}
}

func (x *Exchange) run(steps func(x *Exchange) (StoredResponse, error)) (StoredResponse, error) {
	decoded, err := x.operation.Request.decode(x.request)
	if err != nil {
		return StoredResponse{}, err
	}

	x.decoded = decoded

	return steps(x)
}

func panicError(panicked any) error {
	if err, isError := panicked.(error); isError {
		return fmt.Errorf("panic: %w", err)
	}

	return fmt.Errorf("panic: %v", panicked)
}

func isClientGone(received context.Context, err error) bool {
	return errors.Is(err, context.Canceled) && errors.Is(received.Err(), context.Canceled)
}

// Report gives an unexpected error to ReportUnexpected, or logs it. The app's function may panic: both errors are
// then logged. For adapters.
func (r Request) Report(ctx context.Context, err error, failure Failure) {
	if r.ReportUnexpected == nil {
		logUnexpected(ctx, err, failure)

		return
	}

	defer func() {
		if panicked := recover(); panicked != nil {
			logUnexpected(ctx, err, failure)
			logUnexpected(ctx, fmt.Errorf("the app's function for unexpected errors panicked: %v", panicked), failure)
		}
	}()

	r.ReportUnexpected(err, failure)
}

func logUnexpected(ctx context.Context, err error, failure Failure) {
	slog.ErrorContext(ctx, "seampact: unexpected error",
		"api", failure.API, "operation", failure.Operation, "error", err, "stack", string(failure.Stack))
}
