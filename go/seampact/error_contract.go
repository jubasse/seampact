package seampact

import (
	"math"
	"net/http"
	"strconv"
)

const millisecondsPerSecond = 1000

// DelayUnit is the unit a header writes a delay in.
type DelayUnit int

const (
	// DelayInSeconds writes whole seconds, rounded up.
	DelayInSeconds DelayUnit = iota
	// DelayInMilliseconds writes the delay as it is.
	DelayInMilliseconds
)

// DelayHeader is a header that repeats a delay an error carries, such as Retry-After. For generated code.
type DelayHeader struct {
	Name string
	// Parameter is the error's parameter that holds the delay in milliseconds, by its wire name.
	Parameter string
	Unit      DelayUnit
}

// retryAfter carries ErrorDetail.RetryAfterMs for a code the contract gives no header of its own.
var retryAfter = DelayHeader{Name: "Retry-After"}

// ErrorContract is an error code of the contract. For generated code.
type ErrorContract struct {
	Code   string
	Status int
	Nature string
	// Title is empty when the contract writes none.
	Title string
	// RequiredParams are the names of the parameters it never goes without, a union's discriminator among them.
	RequiredParams []string
	// DelayHeader is nil for none.
	DelayHeader *DelayHeader
	// Sensitive parameters make a reply that no cache may store.
	Sensitive bool
}

// ErrorFormat is how an api writes its errors. For generated code.
type ErrorFormat struct {
	// Media is the reply's Content-Type.
	Media string
	// Body reads the slots code, status, nature, title and params; the last two may have no value.
	Body Template
	// AbsentNull writes null for a member without a value, which is left out otherwise.
	AbsentNull bool
}

// errorData is what one error adds to its code.
type errorData struct {
	redacted

	// params is nil for an error without parameters.
	params *Value
	// retryAfterMs is none at zero.
	retryAfterMs int64
}

func (f ErrorFormat) reply(contract *ErrorContract, data errorData) StoredResponse {
	slots := []member{
		{name: "code", value: textValue(contract.Code)},
		{name: "status", value: integerValue(contract.Status)},
		{name: "nature", value: textValue(contract.Nature)},
	}

	if contract.Title != "" {
		slots = append(slots, member{name: "title", value: textValue(contract.Title)})
	}

	if data.params != nil {
		slots = append(slots, member{name: "params", value: *data.params})
	}

	body := renderBody(f.Body, templateScope{slots: slots, absentNull: f.AbsentNull})

	return StoredResponse{Status: contract.Status, Header: f.header(contract, data), Body: appendJSON(nil, body)}
}

func (f ErrorFormat) header(contract *ErrorContract, data errorData) http.Header {
	header := http.Header{}
	header.Set("Content-Type", f.Media)

	delayHeader := retryAfter
	if contract.DelayHeader != nil {
		delayHeader = *contract.DelayHeader
	}

	if delayMs, hasDelay := data.delayMs(delayHeader.Parameter); hasDelay {
		header.Set(delayHeader.Name, delayHeader.Unit.text(delayMs))
	}

	if contract.Sensitive {
		header.Set("Cache-Control", "no-store")
	}

	return header
}

// delayMs reads the parameter, which the contract may leave optional, then the delay the app gave beside it.
func (d errorData) delayMs(parameter string) (float64, bool) {
	if d.params != nil && parameter != "" {
		declared, _ := findMember(d.params.members, parameter)
		if delay, isNumber := declared.Float64(); isNumber && delay >= 0 {
			return delay, true
		}
	}

	return float64(d.retryAfterMs), d.retryAfterMs > 0
}

func (u DelayUnit) text(delayMs float64) string {
	delay := delayMs
	if u == DelayInSeconds {
		delay = math.Ceil(delayMs / millisecondsPerSecond)
	}

	// Abs takes the sign of a negative zero away.
	return strconv.FormatFloat(math.Abs(delay), 'f', -1, 64)
}
