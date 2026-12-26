package seampact

// ContractError is an error the contract declares. The boundary finds it through wrapping, by value or by pointer.
type ContractError interface {
	error
	ContractError() ErrorDetail
}

// ErrorDetail is what the boundary renders of a contract error.
type ErrorDetail struct {
	// API and Code are the contract's ids of the api and of the error.
	API, Code string
	// Params is the generated struct of the error's parameters, or nil.
	Params any
	// RetryAfterMs is the delay to announce to the client, in milliseconds; none at zero.
	RetryAfterMs int64
}

// Violation is what an app input rule refuses: its rule, answered as app.<rule>, and the JSON Pointer of the value
// inside the part of the request the rule reads.
type Violation struct{ Rule, Pointer string }

// Failure says where an unexpected error happened.
type Failure struct {
	// API and Operation are the contract's ids.
	API, Operation string
	// Stack is the one of a recovered panic, nil for an error.
	Stack []byte
}
