package seampact

import "slices"

// itemSlot is the slot TemplateEach and TemplateGroup bind to the element they are at.
const itemSlot = "item"

// Template is the JSON a wire format of the contract writes, filled with the slots of one reply. A slot the reply does
// not fill has no value, which differs from one filled with null. For generated code.
type Template interface {
	// render is false for no value.
	render(scope templateScope) (jsonValue, bool)
}

// TemplatePart is a piece of a text a template composes, or the name of a member: a TemplateText or a TemplateSlot. For
// generated code.
type TemplatePart interface {
	// text is false for no value.
	text(scope templateScope) (string, bool)
}

// TemplateSlot is a value of the reply as it is: a slot, then the members that lead from it to the value. For generated
// code.
type TemplateSlot struct {
	Slot    string
	Members []string
}

// TemplateText is a fixed text. For generated code.
type TemplateText string

// TemplateNumber is a fixed number, as JSON writes it. For generated code.
type TemplateNumber string

// TemplateBool is a fixed boolean. For generated code.
type TemplateBool bool

// TemplateNull is null. For generated code.
type TemplateNull struct{}

// TemplateJoin is a text made of its parts. It has no value when one of them has none. For generated code.
type TemplateJoin []TemplatePart

// TemplateObject is an object. It has no value when it is left without a member. For generated code.
type TemplateObject struct {
	Members []TemplateMember
	// Merge is a slot whose members join the object and win over those of the same name, empty for none.
	Merge string
}

// TemplateMember is a member of an object. It is left out when its name has no value. For generated code.
type TemplateMember struct {
	Name  TemplatePart
	Value Template
}

// TemplateList is a list of the templates that have a value. For generated code.
type TemplateList []Template

// TemplateEach is a list of what Item writes for each element of the slot Of, read as the slot "item". For generated
// code.
type TemplateEach struct {
	Of   string
	Item Template
}

// TemplateGroup is an object of lists: what Item writes for each element of the slot Of, under the key By writes for
// it. An element without a key is dropped. For generated code.
type TemplateGroup struct {
	Of   string
	By   TemplateJoin
	Item Template
}

// templateScope is what a template reads.
type templateScope struct {
	redacted

	slots []member
	// item is the element a TemplateEach or a TemplateGroup is at, nil outside of them.
	item *jsonValue
	// absentNull writes null for a member without a value, which is left out otherwise.
	absentNull bool
	// exactNumbers writes a number of a text with every digit it has, as a page does for a count past 2^53.
	exactNumbers bool
}

func (s templateScope) slot(name string) (jsonValue, bool) {
	if s.item != nil && name == itemSlot {
		return *s.item, true
	}

	return findMember(s.slots, name)
}

func (s templateScope) elements(slot string) ([]jsonValue, bool) {
	list, isFilled := s.slot(slot)

	return list.items, isFilled && list.kind == kindArray
}

func (s templateScope) at(element *jsonValue) templateScope {
	s.item = element

	return s
}

// renderBody is the value at the top of a body or of an error's parameters: {} when the template has none.
func renderBody(template Template, scope templateScope) jsonValue {
	body, hasValue := template.render(scope)
	if !hasValue {
		return jsonValue{kind: kindObject}
	}

	return body
}

func (t TemplateSlot) render(scope templateScope) (jsonValue, bool) {
	value, isFilled := scope.slot(t.Slot)

	for _, name := range t.Members {
		if !isFilled {
			break
		}

		value, isFilled = findMember(value.members, name)
	}

	return value, isFilled
}

func (t TemplateSlot) text(scope templateScope) (string, bool) {
	value, _ := t.render(scope)

	return scalarText(value, scope)
}

// scalarText writes a string as it is, a number or a boolean as JavaScript does unless the scope keeps every digit.
// Nothing else reads as text.
func scalarText(value jsonValue, scope templateScope) (string, bool) {
	switch value.kind {
	case kindText:
		return value.text, true
	case kindNumber:
		if scope.exactNumbers {
			return value.text, true
		}

		return string(appendCanonical(nil, value)), true
	case kindTrue, kindFalse:
		return string(appendCanonical(nil, value)), true
	default:
		return "", false
	}
}

func (t TemplateText) render(templateScope) (jsonValue, bool) { return textValue(string(t)), true }

func (t TemplateText) text(templateScope) (string, bool) { return string(t), true }

func (t TemplateNumber) render(templateScope) (jsonValue, bool) {
	return jsonValue{kind: kindNumber, text: string(t)}, true
}

func (t TemplateBool) render(templateScope) (jsonValue, bool) {
	if t {
		return jsonValue{kind: kindTrue}, true
	}

	return jsonValue{kind: kindFalse}, true
}

func (TemplateNull) render(templateScope) (jsonValue, bool) { return jsonValue{kind: kindNull}, true }

func (t TemplateJoin) render(scope templateScope) (jsonValue, bool) {
	text, hasValue := t.text(scope)

	return textValue(text), hasValue
}

func (t TemplateJoin) text(scope templateScope) (string, bool) {
	var joined []byte

	for _, part := range t {
		text, hasValue := part.text(scope)
		if !hasValue {
			return "", false
		}

		joined = append(joined, text...)
	}

	return string(joined), true
}

func (t TemplateObject) render(scope templateScope) (jsonValue, bool) {
	object := jsonValue{kind: kindObject}

	for _, each := range t.Members {
		name, isNamed := each.Name.text(scope)
		if !isNamed {
			continue
		}

		value, hasValue := each.Value.render(scope)
		if !hasValue && !scope.absentNull {
			continue
		}

		if !hasValue {
			value = jsonValue{kind: kindNull}
		}

		if !replaceMember(object.members, name, value) {
			object.members = append(object.members, member{name: name, value: value})
		}
	}

	merged, _ := scope.slot(t.Merge)

	// A merged object names nothing twice, so only the members the format wrote are searched.
	writtenCount := len(object.members)

	for _, each := range merged.members {
		if !replaceMember(object.members[:writtenCount], each.name, each.value) {
			object.members = append(object.members, each)
		}
	}

	return object, len(object.members) > 0
}

func replaceMember(members []member, name string, value jsonValue) bool {
	position := slices.IndexFunc(members, func(each member) bool { return each.name == name })
	if position < 0 {
		return false
	}

	members[position].value = value

	return true
}

func (t TemplateList) render(scope templateScope) (jsonValue, bool) {
	list := jsonValue{kind: kindArray}

	for _, each := range t {
		if value, hasValue := each.render(scope); hasValue {
			list.items = append(list.items, value)
		}
	}

	return list, true
}

func (t TemplateEach) render(scope templateScope) (jsonValue, bool) {
	elements, isList := scope.elements(t.Of)
	if !isList {
		return jsonValue{}, false
	}

	list := jsonValue{kind: kindArray}

	for position := range elements {
		if value, hasValue := t.Item.render(scope.at(&elements[position])); hasValue {
			list.items = append(list.items, value)
		}
	}

	return list, true
}

func (t TemplateGroup) render(scope templateScope) (jsonValue, bool) {
	elements, isList := scope.elements(t.Of)
	if !isList {
		return jsonValue{}, false
	}

	groups := jsonValue{kind: kindObject}
	positions := make(map[string]int)

	for index := range elements {
		at := scope.at(&elements[index])
		key, hasKey := t.By.text(at)
		value, hasValue := t.Item.render(at)

		if !hasKey || !hasValue {
			continue
		}

		position, isKnown := positions[key]
		if !isKnown {
			position = len(groups.members)
			positions[key] = position
			groups.members = append(groups.members, member{name: key, value: jsonValue{kind: kindArray}})
		}

		group := &groups.members[position].value
		group.items = append(group.items, value)
	}

	return groups, true
}
