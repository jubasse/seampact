package seampact

import (
	"encoding/json/jsontext"
	"iter"
	"math"
	"slices"
	"strconv"
	"time"
)

// The rules a cursor refuses by itself, beside those of its checks.
const (
	ruleRequired    = "required"
	ruleUnknownKeys = "unknownKeys"
	ruleFormat      = "format"
	ruleMinimum     = "minimum"
	ruleMaximum     = "maximum"
	ruleMultipleOf  = "multipleOf"

	ruleExclusiveCursors = "exclusiveCursors"
)

// maxSafeInteger is the largest whole number every server and client reads exactly; a larger one needs int64.
const maxSafeInteger = 1<<53 - 1

// Cursor is a value of a request, its place, and where its issues go. The generated checks read the typed input
// through it: a value it refuses reads as the zero one, and the request is then answered with the issues. It prints
// as [redacted]. For generated code.
type Cursor struct {
	redacted

	// value is shared: a list of a million items copies none.
	value  *jsonValue
	in     RequestPart
	parent *Cursor
	// name is the member's in an object, position the item's in a list.
	name     string
	position int
	issues   *Issues
	// held takes the unknown members of this value in the place of issues, while they are held back.
	held *Issues
}

// member and item share their parent, which outlives the call.
func (c *Cursor) member(name string, value *jsonValue) Cursor {
	return Cursor{value: value, in: c.in, parent: c, name: name, issues: c.issues}
}

func (c *Cursor) item(position int) Cursor {
	return Cursor{value: &c.value.items[position], in: c.in, parent: c, position: position, issues: c.issues}
}

// step is the place of the value in its parent.
func (c *Cursor) step() string {
	if c.parent.value.kind == kindArray {
		return "/" + strconv.Itoa(c.position)
	}

	return pointerStep(c.name)
}

func (c Cursor) pointer() string {
	var steps []string
	for at := &c; at.parent != nil; at = at.parent {
		steps = append(steps, at.step())
	}

	slices.Reverse(steps)

	var pointer []byte
	for _, step := range steps {
		pointer = append(pointer, step...)
	}

	return string(pointer)
}

// Refuse records the rule this value breaks.
func (c Cursor) Refuse(rule string) {
	if c.issues.isFull() {
		return
	}

	c.issues.add(issue{In: c.in, Pointer: c.pointer(), Rule: rule})
}

// IsNull tells a JSON null.
func (c Cursor) IsNull() bool { return c.value.kind == kindNull }

// JSON is the value as it was sent, for a member the contract leaves opaque.
func (c Cursor) JSON() jsontext.Value { return appendJSON(nil, *c.value) }

// Text reads a string.
func (c Cursor) Text(checks ...Check[string]) string {
	if c.value.kind != kindText {
		c.Refuse(ruleType)

		return ""
	}

	return checked(c, c.value.text, checks)
}

// Enum reads a value of an enum. One of another type breaks the enum too, not its type, as on the other servers.
func (c Cursor) Enum(oneOf Check[string]) string {
	if c.value.kind != kindText {
		c.Refuse(oneOf.rule)

		return ""
	}

	return checked(c, c.value.text, []Check[string]{oneOf})
}

// Boolean reads a boolean.
func (c Cursor) Boolean() bool {
	if c.value.kind != kindTrue && c.value.kind != kindFalse {
		c.Refuse(ruleType)
	}

	return c.value.kind == kindTrue
}

// Integer reads a whole number in the range a double holds exactly. One past it breaks a bound.
func (c Cursor) Integer(checks ...Check[int64]) int64 {
	if double, isNumber := c.value.Float64(); isNumber && math.Abs(double) > maxSafeInteger {
		return c.unsafeInteger(double, checks)
	}

	integer, isWhole := c.value.Int64()
	if !isWhole {
		c.Refuse(ruleType)

		return 0
	}

	return checked(c, integer, checks)
}

// unsafeInteger refuses a number past the safe range and reads the nearest one inside it in its place, so the bounds
// of the contract are still checked. Its step is not: the number it would hold for is not the one sent.
func (c Cursor) unsafeInteger(double float64, checks []Check[int64]) int64 {
	rule, nearest := ruleMaximum, int64(maxSafeInteger)
	if double < 0 {
		rule, nearest = ruleMinimum, -maxSafeInteger
	}

	c.Refuse(rule)

	bounds := slices.DeleteFunc(slices.Clone(checks), func(check Check[int64]) bool { return check.rule == ruleMultipleOf })

	return checked(c, nearest, bounds)
}

// Int64 reads an int64 the contract sends as a JSON number.
func (c Cursor) Int64(checks ...Check[int64]) int64 {
	integer, isWhole := c.value.Int64()
	if !isWhole {
		c.Refuse(ruleType)

		return 0
	}

	return checked(c, integer, checks)
}

// Int64Text reads an int64 the contract sends as a string of digits.
func (c Cursor) Int64Text(checks ...Check[int64]) int64 {
	if c.value.kind != kindText {
		c.Refuse(ruleType)

		return 0
	}

	integer, err := strconv.ParseInt(c.value.text, 10, 64)
	if err != nil || !int64Digits.MatchString(c.value.text) {
		c.Refuse(ruleFormat)

		return 0
	}

	return checked(c, integer, checks)
}

// Number reads a number as the nearest double.
func (c Cursor) Number(checks ...Check[float64]) float64 {
	number, isNumber := c.value.Float64()
	if !isNumber || math.IsInf(number, 0) {
		c.Refuse(ruleType)

		return 0
	}

	return checked(c, number, checks)
}

// DateTime reads an RFC 3339 date-time, with its offset; the checks read its text.
func (c Cursor) DateTime(checks ...Check[string]) time.Time {
	if c.value.kind != kindText {
		c.Refuse(ruleType)

		return time.Time{}
	}

	instant, isDateTime := parseDateTime(c.value.text)
	if !isDateTime {
		c.Refuse(ruleFormat)
	}

	checked(c, c.value.text, checks)

	return instant
}

// Items reads a list. It is empty, never nil, for an empty one.
func (c Cursor) Items() []Cursor {
	if c.value.kind != kindArray {
		c.Refuse(ruleType)

		return nil
	}

	items := make([]Cursor, len(c.value.items))
	for position := range items {
		items[position] = c.item(position)
	}

	return items
}

// Object reads an object; it is false for another value.
func (c Cursor) Object() (ObjectCursor, bool) {
	if c.value.kind != kindObject {
		c.Refuse(ruleType)

		return ObjectCursor{}, false
	}

	return ObjectCursor{at: &c}, true
}

// ObjectCursor is an object under check. For generated code.
type ObjectCursor struct {
	redacted

	at *Cursor
}

// RefuseUnknown refuses each member the contract does not name. An object the contract leaves open skips it.
func (o ObjectCursor) RefuseUnknown(known ...string) {
	for position := range o.at.value.members {
		each := &o.at.value.members[position]

		if !slices.Contains(known, each.name) {
			unknown := o.at.member(each.name, &each.value)
			if o.at.held != nil {
				unknown.issues = o.at.held
			}

			unknown.Refuse(ruleUnknownKeys)
		}
	}
}

// HoldUnknown gives the value with the report of its own unknown members held back until release is called: the
// proofs sent beside them are checked, and reported, first. For generated code.
func (c Cursor) HoldUnknown() (held Cursor, release func()) {
	unknown := &Issues{}
	c.held = unknown

	return c, func() {
		for _, each := range unknown.list {
			c.issues.add(each)
		}
	}
}

// Optional reads a member; it is false when the member is absent.
func (o ObjectCursor) Optional(name string) (Cursor, bool) {
	members := o.at.value.members

	position := slices.IndexFunc(members, func(each member) bool { return each.name == name })
	if position < 0 {
		return Cursor{}, false
	}

	return o.at.member(name, &members[position].value), true
}

// Required reads a member and refuses its absence.
func (o ObjectCursor) Required(name string) (Cursor, bool) {
	found, isPresent := o.Optional(name)
	if !isPresent {
		o.RefuseMember(name, ruleRequired)
	}

	return found, isPresent
}

// RefuseMember records the rule the absence of a member breaks.
func (o ObjectCursor) RefuseMember(name, rule string) {
	o.at.member(name, &jsonValue{}).Refuse(rule)
}

// RefuseBothCursors refuses the member before when after was sent too: a page starts from one cursor, even an empty one.
func (o ObjectCursor) RefuseBothCursors(after, before string) {
	_, isAfterSent := o.Optional(after)

	if found, isBeforeSent := o.Optional(before); isAfterSent && isBeforeSent {
		found.Refuse(ruleExclusiveCursors)
	}
}

// Members gives every member in the order sent, for a map.
func (o ObjectCursor) Members() iter.Seq2[string, Cursor] {
	return func(yield func(string, Cursor) bool) {
		for position := range o.at.value.members {
			each := &o.at.value.members[position]

			if !yield(each.name, o.at.member(each.name, &each.value)) {
				return
			}
		}
	}
}
