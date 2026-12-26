package seampact

import "strings"

// RequestPart is the part of a request an issue is about, as a reply names it.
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

// Issue is one rule of the contract a request breaks. It never holds the value sent.
type Issue struct {
	In RequestPart
	// Pointer is the JSON Pointer of the value inside that part, empty for the whole of it.
	Pointer string
	// Rule is the rule's name in the contract.
	Rule string
}

var pointerEscapes = strings.NewReplacer("~", "~0", "/", "~1")

// pointerStep is a name as one step of a JSON Pointer.
func pointerStep(name string) string { return "/" + pointerEscapes.Replace(name) }
