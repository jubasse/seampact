package seampact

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
