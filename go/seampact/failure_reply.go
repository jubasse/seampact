package seampact

import (
	"errors"
	"fmt"
	"net/http"
	"slices"
)

// failureReply is the reply of a request that fails.
type failureReply struct {
	reply StoredResponse
	// unexpected is the cause of a 500, for the app's hook or the log, nil for an error the contract declares.
	unexpected error
}

// RenderNotFound is the reply of a path the api owns and does not serve: a bare 404 when the contract has no code for
// it. For adapters.
func (a *API) RenderNotFound() StoredResponse {
	if a.NotFound == nil {
		return StoredResponse{Status: http.StatusNotFound, Header: http.Header{}}
	}

	return a.ErrorFormat.reply(a.NotFound, errorData{})
}

// failure renders an error of a step, a hook or the handler. What the operation does not declare is a 500 that says
// nothing of its cause.
func (a *API) failure(operation *Operation, err error) failureReply {
	if errors.Is(err, errUnknownRoute) {
		return failureReply{reply: a.RenderNotFound()}
	}

	contract, data, unexpected := a.declaredError(operation, err)
	if unexpected != nil {
		return failureReply{reply: a.internalError(operation), unexpected: unexpected}
	}

	return failureReply{reply: operation.ErrorFormat.reply(contract, data)}
}

func (a *API) internalError(operation *Operation) StoredResponse {
	return operation.ErrorFormat.reply(a.InternalError, errorData{})
}

// declaredError is the operation's code for an error. Its own error is the cause of a 500.
func (a *API) declaredError(operation *Operation, err error) (*ErrorContract, errorData, error) {
	if isHidden(err) {
		return nil, errorData{}, err
	}

	if refused, isRefused := refusalOf(err); isRefused {
		return operation.refusalError(refused, err)
	}

	if declared, isDeclared := errors.AsType[ContractError](err); isDeclared {
		return a.contractError(operation, declared.ContractError(), err)
	}

	return nil, errorData{}, err
}

func (o *Operation) refusalError(refused *refusedError, cause error) (*ErrorContract, errorData, error) {
	for _, each := range o.Refusals {
		if each.Role == refused.role {
			return each.Error, each.data(refused.slots), nil
		}
	}

	return nil, errorData{}, fmt.Errorf("operation %q declares no %s code: %w", o.ID, refused.role, cause)
}

func (a *API) contractError(operation *Operation, detail ErrorDetail, cause error) (*ErrorContract, errorData, error) {
	position := slices.IndexFunc(operation.Errors, func(each *ErrorContract) bool { return each.Code == detail.Code })
	if position < 0 || detail.API != a.ID {
		return nil, errorData{}, fmt.Errorf(
			"operation %q of api %q does not declare the code %q of api %q: %w",
			operation.ID, a.ID, detail.Code, detail.API, cause,
		)
	}

	contract := operation.Errors[position]
	data := errorData{retryAfterMs: detail.RetryAfterMs}

	if detail.Params != nil {
		params, err := jsonValueOf(detail.Params)
		if err != nil {
			return nil, errorData{}, fmt.Errorf("the parameters of the code %q: %w", detail.Code, err)
		}

		data.params = &params
	}

	if denied, isDenied := errors.AsType[*fieldDenialError](cause); isDenied {
		data.params = operation.deniedParams(denied, detail.Code, data.params)
	}

	if missing, isMissing := data.missing(contract.RequiredParams); isMissing {
		return nil, errorData{}, fmt.Errorf(
			"the code %q was returned without its required parameter %q; fill the parameters of the error: %w", detail.Code, missing, cause,
		)
	}

	return contract, data, nil
}
