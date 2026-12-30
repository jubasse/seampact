package seampact

import (
	"errors"
	"fmt"
	"reflect"
	"slices"
)

// Decision is the answer of a hook that decides a right or a rule. Its zero value is no answer, never an allowance.
type Decision int

// The answers of a deciding hook. A denial is a declared error of the requirement.
const (
	Undecided Decision = iota
	Allow
)

// ResolvedScope is a scope the app resolved.
type ResolvedScope struct {
	// ID is the scope's id as text.
	ID string
	// Value is what the app attaches to the scope, read back with ScopeValue.
	Value any
}

// ScopeValue is the value the app attached to a scope; it is false for another type than T.
func ScopeValue[T any](scope ResolvedScope) (T, bool) {
	value, ok := scope.Value.(T)

	return value, ok
}

var (
	errNoAnswer   = errors.New("it returned neither an answer nor an error; return one of them")
	errTwoAnswers = errors.New("it returned an answer and an error; return one of them")
)

// hookError is a 500, whatever it wraps: a hook may only deny with the codes of its requirement.
type hookError struct{ cause error }

func (e *hookError) Error() string { return "a hook could not answer: " + e.cause.Error() }

func (e *hookError) Unwrap() error { return e.cause }

// appCallError is a 500 too, for what the app gives besides its hooks: a store or an input rule.
type appCallError struct {
	callee string
	cause  error
}

func (e *appCallError) Error() string { return e.callee + " could not answer: " + e.cause.Error() }

func (e *appCallError) Unwrap() error { return e.cause }

// isHidden is true for an error whose declared code, if it wraps one, is not the client's to read.
func isHidden(err error) bool {
	_, isHookError := errors.AsType[*hookError](err)
	_, isAppCallError := errors.AsType[*appCallError](err)

	return isHookError || isAppCallError
}

// Decide lets a caller go on when a deciding hook answers Allow alone. An error with one of the codes, those of the
// requirement, denies; everything else is an unexpected error. For generated code.
func Decide(decision Decision, err error, codes ...string) error {
	switch {
	case err != nil && decision != Undecided:
		return &hookError{cause: fmt.Errorf("%w: %w", errTwoAnswers, err)}
	case err != nil:
		return denial(err, codes)
	case decision != Allow:
		return &hookError{cause: errNoAnswer}
	default:
		return nil
	}
}

// Answered is the principal or the scope a hook returns, a pointer or an interface. Like Decide, it takes an error
// with one of the codes as a denial, and nil, both and any other error as an unexpected one. For generated code.
func Answered[T any](answer T, err error, codes ...string) (T, error) {
	var none T

	isNone := IsNil(answer)

	switch {
	case err != nil && !isNone:
		return none, &hookError{cause: fmt.Errorf("%w: %w", errTwoAnswers, err)}
	case err != nil:
		return none, denial(err, codes)
	case isNone:
		return none, &hookError{cause: errNoAnswer}
	default:
		return answer, nil
	}
}

// IsDenial is true for what Decide, DecideField or Answered returned when the hook denied, and false when it failed:
// such an error stays a 500, even when it wraps a declared code. For generated code.
func IsDenial(err error) bool {
	return err != nil && !isHidden(err)
}

// IsNil also finds the nil pointer an interface holds. For generated code.
func IsNil(value any) bool {
	reflected := reflect.ValueOf(value)

	return !reflected.IsValid() || reflected.Kind() == reflect.Pointer && reflected.IsNil()
}

func denial(err error, codes []string) error {
	declared, isDeclared := errors.AsType[ContractError](err)
	if !isDeclared {
		return &hookError{cause: err}
	}

	if code := declared.ContractError().Code; !slices.Contains(codes, code) {
		return &hookError{cause: fmt.Errorf("the code %q is not one of its requirement's, %q: %w", code, codes, err)}
	}

	return err
}
