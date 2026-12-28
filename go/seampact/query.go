package seampact

import "strings"

// decodeQuery reads a raw query as a form.
//
// A member the contract does not declare is kept as text, for the input checks to refuse it. So is a repeated one, as
// the list of its values: a proxy that reads the first and a server that reads the last would disagree.
func decodeQuery(declared []Parameter, rawQuery string) jsonValue {
	query := jsonValue{kind: kindObject}
	positions := map[string]int{}

	for rawMember := range strings.SplitSeq(rawQuery, "&") {
		if rawMember == "" {
			continue
		}

		rawName, rawValue, _ := strings.Cut(rawMember, "=")
		name := decodeFormText(rawName)
		value := findParameter(declared, name).decode(rawValue, decodeFormText)

		position, isKnown := positions[name]
		if !isKnown {
			position = len(query.members)
			positions[name] = position
			query.members = append(query.members, member{name: name, value: jsonValue{kind: kindArray}})
		}

		occurrences := &query.members[position].value
		occurrences.items = append(occurrences.items, value)
	}

	for position := range query.members {
		sent := &query.members[position]
		isRepeatedList := findParameter(declared, sent.name).List == RepeatedList

		if !isRepeatedList && len(sent.value.items) == 1 {
			sent.value = sent.value.items[0]
		}
	}

	return query
}

// decodeFormText reads + as a space, keeps a malformed escape and repairs what is not UTF-8.
func decodeFormText(encoded string) string {
	text, _ := percentDecoded(strings.ReplaceAll(encoded, "+", " "))

	return repairedUTF8(text)
}
