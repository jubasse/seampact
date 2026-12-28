package seampact

import "strings"

// RequestPart is the part of a request an issue is about, as a reply names it. For generated code.
type RequestPart string

// The parts of a request.
const (
	InPath   RequestPart = "path"
	InQuery  RequestPart = "query"
	InHeader RequestPart = "header"
	InBody   RequestPart = "body"
)

// ruleType is the rule a value breaks when it is not of the contract's type, or cannot be read at all.
const ruleType = "type"

// issue is one rule of the contract a request breaks. It never holds the value sent.
type issue struct {
	In RequestPart
	// Pointer is the JSON Pointer of the value inside that part, empty for the whole of it.
	Pointer string
	// Rule is the rule's name in the contract.
	Rule string
}

var pointerEscapes = strings.NewReplacer("~", "~0", "/", "~1")

// pointerStep is a name as one step of a JSON Pointer.
func pointerStep(name string) string { return "/" + pointerEscapes.Replace(name) }

// maxReportedIssues is the most issues a reply reports, as on every seampact server.
const maxReportedIssues = 100

// maxPointerBytes ends the list once its pointers hold as much. A pointer repeats the names the client sent: one long
// map key over a hundred wrong values would otherwise be answered a hundred times.
const maxPointerBytes = 64 << 10

// Issues collects what a request gets wrong, in the order it is found. It stops at a hundred issues, or once their
// pointers hold maxPointerBytes, so that the reply never grows much past the request. For generated code; its zero
// value is ready to use.
type Issues struct {
	list         []issue
	pointerBytes int
}

// Any tells whether the request breaks a rule.
func (i *Issues) Any() bool { return len(i.list) > 0 }

func (i *Issues) isFull() bool {
	return len(i.list) >= maxReportedIssues || i.pointerBytes >= maxPointerBytes
}

func (i *Issues) add(issue issue) {
	if i.isFull() {
		return
	}

	i.list = append(i.list, issue)
	i.pointerBytes += len(issue.Pointer)
}

// value is the `issues` datum of an invalid request.
func (i *Issues) value() jsonValue {
	issues := jsonValue{kind: kindArray, items: make([]jsonValue, 0, len(i.list))}

	for _, issue := range i.list {
		issues.items = append(issues.items, jsonValue{kind: kindObject, members: []member{
			{name: "in", value: textValue(string(issue.In))},
			{name: "pointer", value: textValue(issue.Pointer)},
			{name: "rule", value: textValue(issue.Rule)},
		}})
	}

	return issues
}
