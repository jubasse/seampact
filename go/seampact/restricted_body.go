package seampact

import (
	"errors"
	"slices"
	"strings"
)

// eachValue is the segment of a field pointer that stands for each item of a list or each value of a map.
const eachValue = "*"

var pointerUnescaper = strings.NewReplacer("~1", "/", "~0", "~")

var errMisplacedRestrictedBody = errors.New("a RestrictedBody is only written as the Body of a Reply, by the pointer its constructor returned")

// RestrictedBody is the JSON of a handler's body, from which the boundary removes each member the caller has no right
// to. It is the Body of a Reply; the app's own value is never changed. It prints as [redacted]. For generated code.
type RestrictedBody struct {
	redacted

	// schema is the one the pointers of the rights start at.
	schema  string
	isTable bool
	value   jsonValue
}

// RestrictedHolder is an object of a RestrictedBody that has a restricted member, so that its right has to be decided.
// It prints as [redacted], since the key of a map may be the app's data. For generated code.
type RestrictedHolder struct {
	redacted

	steps  []bodyStep
	member string
}

// bodyStep leads from a list to an item by its position, or from an object to a member by its name, which was at that
// position when the holder was found.
type bodyStep struct {
	position int
	name     string
}

// NewRestrictedBody holds the JSON of a value of the schema, or of a list of them. Its error is an unexpected one.
func NewRestrictedBody(schema string, payload any) (*RestrictedBody, error) {
	value, err := jsonValueOf(payload)
	if err != nil {
		return nil, err
	}

	return &RestrictedBody{schema: schema, value: value}, nil
}

// NewRestrictedTable holds the JSON of values of the schema by their key. Its error is an unexpected one.
func NewRestrictedTable(schema string, payload any) (*RestrictedBody, error) {
	table, err := NewRestrictedBody(schema, payload)
	if err != nil {
		return nil, err
	}

	table.isTable = true

	return table, nil
}

// MarshalJSON always fails: the encoder only meets a RestrictedBody that is copied or inside another value.
func (b *RestrictedBody) MarshalJSON() ([]byte, error) {
	return nil, errMisplacedRestrictedBody
}

// Holders are the objects that have the member at the field pointer of the schema, null included, in their order.
// There is none when the body is of another schema. The pointer starts at the schema, so it holds in each item of a
// list or a table of it.
func (b *RestrictedBody) Holders(schema, pointer string) []RestrictedHolder {
	if schema != b.schema {
		return nil
	}

	segments := strings.Split(pointer, "/")[1:]
	for position, segment := range segments {
		segments[position] = pointerUnescaper.Replace(segment)
	}

	if !b.isTable {
		return appendRootHolders(nil, b.value, segments, nil)
	}

	var holders []RestrictedHolder

	for position, entry := range b.value.members {
		holders = appendRootHolders(holders, entry.value, segments, []bodyStep{{position, entry.name}})
	}

	return holders
}

// Subject is the text member of a holder that its right is asked of. It is false when the holder has no such text: the
// right cannot be asked, and Hide is the answer.
func (b *RestrictedBody) Subject(holder RestrictedHolder, name string) (string, bool) {
	object := b.value.at(holder.steps)
	if object == nil {
		return "", false
	}

	subject, _ := findMember(object.members, name)
	if subject.kind != kindText {
		return "", false
	}

	return subject.text, true
}

// Settle keeps the restricted member of a holder when Decide or DecideField returned no error, and removes it
// otherwise. A denial ends there. The error of a hook that failed comes back: nothing of the body may go out.
func (b *RestrictedBody) Settle(holder RestrictedHolder, decided error) error {
	if decided == nil {
		return nil
	}

	b.Hide(holder)

	if IsDenial(decided) {
		return nil
	}

	return decided
}

// Hide removes the restricted member of a holder whose right cannot be asked.
func (b *RestrictedBody) Hide(holder RestrictedHolder) {
	object := b.value.at(holder.steps)
	if object == nil {
		return
	}

	object.members = slices.DeleteFunc(object.members, func(each member) bool { return each.name == holder.member })
}

// at is the value the steps lead to, nil when one of its members has been removed.
func (v *jsonValue) at(steps []bodyStep) *jsonValue {
	reached := v

	for _, step := range steps {
		if reached = reached.child(step); reached == nil {
			return nil
		}
	}

	return reached
}

func (v *jsonValue) child(step bodyStep) *jsonValue {
	if v.kind == kindArray {
		return &v.items[step.position]
	}

	// A member only ever moves to the left, when one before it is removed.
	for position := min(step.position, len(v.members)-1); position >= 0; position-- {
		if v.members[position].name == step.name {
			return &v.members[position].value
		}
	}

	return nil
}

// appendRootHolders adds the holders of a value of the schema, or of each in a list. No segment stands for that list.
func appendRootHolders(holders []RestrictedHolder, value jsonValue, segments []string, steps []bodyStep) []RestrictedHolder {
	if value.kind != kindArray {
		return appendHolders(holders, value, segments, steps)
	}

	for position, item := range value.items {
		holders = appendRootHolders(holders, item, segments, nextSteps(steps, bodyStep{position: position}))
	}

	return holders
}

// appendHolders adds the objects of a value, reached by the steps, that have the member the segments lead to.
func appendHolders(holders []RestrictedHolder, value jsonValue, segments []string, steps []bodyStep) []RestrictedHolder {
	if len(segments) == 0 {
		return holders
	}

	segment, rest := segments[0], segments[1:]

	if value.kind == kindArray {
		if segment != eachValue {
			rest = segments
		}

		for position, item := range value.items {
			holders = appendHolders(holders, item, rest, nextSteps(steps, bodyStep{position: position}))
		}

		return holders
	}

	// The last segment is always the name of a member, even one named *.
	isLast := len(rest) == 0
	isEachValue := segment == eachValue && !isLast

	for position, each := range value.members {
		if each.name != segment && !isEachValue {
			continue
		}

		if isLast {
			return append(holders, RestrictedHolder{steps: steps, member: segment})
		}

		holders = appendHolders(holders, each.value, rest, nextSteps(steps, bodyStep{position, each.name}))
	}

	return holders
}

// nextSteps never writes into the steps, which several holders share.
func nextSteps(steps []bodyStep, next bodyStep) []bodyStep {
	return append(slices.Clip(steps), next)
}
