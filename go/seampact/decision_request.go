package seampact

import "time"

// Purpose is why the boundary asks a right. Its zero value is the requirement of the route; otherwise the right guards
// one field.
type Purpose struct {
	// Pointer is the JSON pointer of the field in its body, with * for each item of a list.
	Pointer string
	// Direction is the body that holds the field.
	Direction FieldDirection
}

// FieldDirection is the body that holds a guarded field. Its zero value is no field.
type FieldDirection int

// The bodies that hold a guarded field.
const (
	_ FieldDirection = iota
	// FieldInput is a field of the request's body.
	FieldInput
	// FieldOutput is a field of the reply's body.
	FieldOutput
)

// ThrottleBucket is what a throttle rule counts a request in.
type ThrottleBucket struct {
	// ID is the bucket's id in the contract.
	ID string
	// Key is what this request counts under, of fixed size.
	Key string
	// Limit is the number of requests the contract allows in a window; zero means that the contract gives none.
	Limit int64
	// Window is the length of the window; zero means that the contract gives none.
	Window time.Duration
}
