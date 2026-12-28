package seampact

import "slices"

// fieldDenialError is the denial of a right on a member the client sent. Its reply may say which member.
type fieldDenialError struct {
	pointer string
	cause   error
}

func (e *fieldDenialError) Error() string {
	return "the member " + e.pointer + " is refused: " + e.cause.Error()
}

func (e *fieldDenialError) Unwrap() error { return e.cause }

// DecideField is Decide for a restricted member of the body, at that JSON pointer. A denial also gets the parameters
// the contract writes for a refused member. For generated code.
func DecideField(pointer string, decision Decision, err error, codes ...string) error {
	refused := Decide(decision, err, codes...)
	if refused == nil {
		return nil
	}

	return &fieldDenialError{pointer: pointer, cause: refused}
}

// deniedParams adds to the parameters of a denial those its code has as the operation's forbidden role.
func (o *Operation) deniedParams(denied *fieldDenialError, code string, params *jsonValue) *jsonValue {
	position := slices.IndexFunc(o.Refusals, func(each RefusalContract) bool {
		return each.Role == RefusalForbidden && each.Error.Code == code && each.Params != nil
	})
	if position < 0 {
		return params
	}

	rendered := o.Refusals[position].data([]member{{name: "pointer", value: textValue(denied.pointer)}}).params
	if params == nil || params.kind != kindObject {
		return rendered
	}

	// The contract's own come last, so they win over the denial's.
	kept := slices.DeleteFunc(slices.Clone(params.members), func(each member) bool {
		_, isRendered := findMember(rendered.members, each.name)

		return isRendered
	})

	return &jsonValue{kind: kindObject, members: append(kept, rendered.members...)}
}
