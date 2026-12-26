package seampact

import (
	"net/http"
)

var (
	wholeTextChecks = []Check[string]{
		MinLength(0), MaxLength(costLimitBytes), Pattern(uuidText), UUID(), Date(), OneOf("a", "b"),
	}
	wholeNumberChecks = []Check[float64]{Minimum(-1.0), ExclusiveMaximum(1e9), MultipleOf[float64]("0.1")}
)

// wholeInput is an operation whose steps read all of its input, on the template and with the body it is given.
func wholeInput(template string, body *BodyContract) (*API, *Operation) {
	api, _ := tasksAPI()

	refusal := func(role RefusalRole, status int, params Template) RefusalContract {
		return RefusalContract{Role: role, Error: &ErrorContract{Code: string(role), Status: status, Nature: "refused"}, Params: params}
	}

	operation := &Operation{
		ID: "readWhole", Method: http.MethodPut, ErrorFormat: problemFormat,
		Request: RequestContract{
			Template: template,
			Query:    []Parameter{{Name: "sort", List: CommaList}},
			Headers:  []Parameter{{Name: "x-tags", List: CommaList}},
			Body:     body,
		},
		Refusals: []RefusalContract{
			refusal(RefusalSchemaInvalid, 400, TemplateObject{Members: []TemplateMember{slotMember("issues")}}),
			refusal(RefusalUnauthenticated, 401, nil),
			refusal(RefusalCSRFInvalid, 403, nil),
			refusal(RefusalPayloadTooLarge, 413, nil),
			refusal(RefusalUnsupportedMediaType, 415, nil),
		},
		Responses: []ResponseContract{{Status: 200, Media: "application/json", ETag: true}, {Status: 204}},
	}
	api.Operations = []*Operation{operation}

	return api, operation
}

// wholeInputSteps read every value of the input, then answer its body, or its issues.
func wholeInputSteps(read func(at Cursor)) func(x *Exchange) (StoredResponse, error) {
	return func(x *Exchange) (StoredResponse, error) {
		var issues Issues

		for _, part := range []ObjectCursor{x.Path(&issues), x.Query(&issues), x.Headers(&issues)} {
			for _, value := range part.Members() {
				read(value)
			}
		}

		body, isSent := x.OptionalBody(&issues)
		if isSent {
			read(body)
		}

		if issues.Any() {
			return StoredResponse{}, x.Invalid(&issues)
		}

		if !isSent {
			return x.Reply(Reply{Status: http.StatusNoContent})
		}

		return x.Reply(Reply{Status: http.StatusOK, Body: body.JSON()})
	}
}

// readAsSent reads each value as what it is, so none is refused.
func readAsSent(at Cursor) {
	switch at.value.kind {
	case kindArray:
		for _, item := range at.Items(MinItems(0)) {
			readAsSent(item)
		}
	case kindObject:
		object, _ := at.Object()

		for _, value := range object.Members() {
			readAsSent(value)
		}
	case kindText:
		at.Text()
	case kindNumber:
		at.Number()
	case kindNull:
		at.IsNull()
	default:
		at.Boolean()
	}
}

// readChecked runs the checks of the contract on each value, which most of them break.
func readChecked(at Cursor) {
	switch at.value.kind {
	case kindArray:
		for _, item := range at.Items(MaxItems(1)) {
			readChecked(item)
		}
	case kindObject:
		object, _ := at.Object()
		object.RefuseUnknown("a", "b")
		object.Required("name")

		for _, value := range object.Members() {
			readChecked(value)
		}
	case kindText:
		at.Text(wholeTextChecks...)
		at.DateTime()
		at.Int64Text()
	default:
		at.Number(wholeNumberChecks...)
		at.Integer()
		at.Int64()
	}
}
