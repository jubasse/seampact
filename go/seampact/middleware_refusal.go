package seampact

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"slices"
	"strconv"
	"strings"
	"time"
)

// MiddlewareRefusal is a request the app's middleware refused outside the boundary. For adapters.
type MiddlewareRefusal struct {
	Status int
	// RetryAfter is the header of that name the middleware set, or "".
	RetryAfter string
	// Cause is the middleware's error. It is only reported.
	Cause error
}

// RenderRefusal writes a 401, a 403 or a 429 of the app's middleware as the operation's own: the code of the
// status's role, else its one code of that status. One it cannot write is the api's 500, reported with its fix. It is
// false for another status, or where no operation serves the request: the reply is then the app's. For adapters.
func (a *API) RenderRefusal(ctx context.Context, request Request, refusal MiddlewareRefusal) (StoredResponse, bool) {
	role, isRefusal := roleOfStatus(refusal.Status)
	operation, isServed := a.operationServing(request)

	if !isRefusal || !isServed {
		return StoredResponse{}, false
	}

	contract, data, err := operation.middlewareError(role, refusal)
	if err != nil {
		request.Report(ctx, err, Failure{API: a.ID, Operation: operation.ID})

		return a.internalError(operation), true
	}

	return operation.ErrorFormat.reply(contract, data), true
}

func roleOfStatus(status int) (RefusalRole, bool) {
	switch status {
	case http.StatusUnauthorized:
		return RefusalUnauthenticated, true
	case http.StatusForbidden:
		return RefusalForbidden, true
	case http.StatusTooManyRequests:
		return RefusalRateLimited, true
	default:
		return "", false
	}
}

func (a *API) operationServing(request Request) (*Operation, bool) {
	for _, operation := range a.operationsAt(request.ReceivedPath) {
		if slices.Contains(operation.servedMethods(), request.Method) {
			return operation, true
		}
	}

	return nil, false
}

// middlewareError is the operation's code for a refusal. Its error is the cause of a 500.
func (o *Operation) middlewareError(role RefusalRole, refusal MiddlewareRefusal) (*ErrorContract, errorData, error) {
	contract, template, err := o.codeOfRefusal(role, refusal.Status)
	if err != nil {
		return nil, errorData{}, errors.Join(err, refusal.Cause)
	}

	var (
		data  errorData
		slots []member
	)

	if delayMs, hasDelay := delayOf(refusal.RetryAfter, time.Now()); hasDelay && role == RefusalRateLimited {
		data.retryAfterMs = delayMs
		slots = append(slots, member{name: "retryAfterMs", value: integerValue(delayMs)})
	}

	if template != nil {
		params := renderBody(template, templateScope{slots: slots})
		if len(params.members) > 0 {
			data.params = &params
		}
	}

	if missing, isMissing := data.missing(contract.RequiredParams); isMissing {
		return nil, errorData{}, errors.Join(fmt.Errorf(
			"a middleware's %d on the operation %q is its code %q, whose parameter %q nothing fills: answer that code from a hook or the handler",
			refusal.Status, o.ID, contract.Code, missing,
		), refusal.Cause)
	}

	return contract, data, nil
}

func (o *Operation) codeOfRefusal(role RefusalRole, status int) (*ErrorContract, Template, error) {
	codes := slices.Clone(o.Errors)

	for _, each := range o.Refusals {
		if each.Role == role {
			return each.Error, each.Params, nil
		}

		codes = append(codes, each.Error)
	}

	var (
		names []string
		found *ErrorContract
	)

	for _, each := range codes {
		if each.Status == status && !slices.Contains(names, each.Code) {
			names = append(names, each.Code)
			found = each
		}
	}

	switch len(names) {
	case 0:
		return nil, nil, fmt.Errorf("a middleware answered %d, a status the operation %q does not declare", status, o.ID)
	case 1:
		return found, nil, nil
	default:
		return nil, nil, fmt.Errorf(
			"a middleware's %d on the operation %q is one of its codes %s: answer the one it means from a hook or the handler",
			status, o.ID, strings.Join(names, ", "),
		)
	}
}

func (d errorData) missing(required []string) (string, bool) {
	for _, name := range required {
		if d.params == nil {
			return name, true
		}

		if _, isFilled := findMember(d.params.members, name); !isFilled {
			return name, true
		}
	}

	return "", false
}

// delayOf reads a Retry-After, seconds or a date, in milliseconds. It never exceeds what a contract can carry.
func delayOf(retryAfter string, now time.Time) (int64, bool) {
	text := strings.TrimSpace(retryAfter)

	seconds, err := strconv.ParseUint(text, 10, 64)
	if err == nil || errors.Is(err, strconv.ErrRange) {
		return int64(min(seconds, maxSafeInteger/millisecondsPerSecond) * millisecondsPerSecond), true
	}

	date, err := http.ParseTime(text)
	if err != nil {
		return 0, false
	}

	return min(max(0, date.Sub(now).Milliseconds()), maxSafeInteger), true
}
