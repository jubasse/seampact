package seampact

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
)

// anyEntityTag matches every version, so it names none.
const anyEntityTag = "*"

// entityTag also reads a weak tag: a server or a proxy that compresses weakens the tag of the same version.
var entityTag = regexp.MustCompile(`^(?:W/)?"([^"]*)"$`)

// VersionHeader is the declared header in which a write sends the version it read. For generated code.
type VersionHeader struct {
	// Name is in lower case.
	Name string
	// IsEntityTag is true for If-Match, whose version stands between quotes.
	IsEntityTag bool
}

// SentVersion is the version a write sends in a header, without the quotes of an entity tag. Its error refuses a
// request without a version, or whose tag can match none. The generated step calls it before it refuses the input for
// its issues, and gives the handler the version of an entity tag in place of the header. The handler compares it with
// the stored one. For generated code.
func (x *Exchange) SentVersion() (string, error) {
	contract := x.operation.VersionHeader
	if contract == nil {
		return "", fmt.Errorf("operation %q reads no version from a header in its contract; run seampact generate again", x.operation.ID)
	}

	isVersion := func(header Parameter) bool { return header.Name == contract.Name }
	if !slices.ContainsFunc(x.operation.Request.Headers, isVersion) {
		return "", fmt.Errorf(
			"operation %q does not declare its version header %q; run seampact generate again", x.operation.ID, contract.Name,
		)
	}

	text, _ := headerText(x.request.Header, contract.Name)
	sent := strings.Trim(text, headerWhitespace)

	if sent == "" || contract.IsEntityTag && sent == anyEntityTag {
		return "", &refusedError{role: RefusalPreconditionRequired}
	}

	if !contract.IsEntityTag {
		return sent, nil
	}

	tag := entityTag.FindStringSubmatch(sent)
	if tag == nil {
		return "", &refusedError{role: RefusalPreconditionFailed}
	}

	x.entityTagVersion = &tag[1]

	return tag[1], nil
}

// handedRequest is the request as the handler reads it, with the version of its entity tag. The checks of the input read
// the header as sent.
func (x *Exchange) handedRequest() decodedRequest {
	handed := x.decoded
	if x.entityTagVersion == nil {
		return handed
	}

	handed.headers.members = slices.Clone(handed.headers.members)

	for position, header := range handed.headers.members {
		if header.name == x.operation.VersionHeader.Name {
			handed.headers.members[position].value = textValue(*x.entityTagVersion)
		}
	}

	return handed
}
