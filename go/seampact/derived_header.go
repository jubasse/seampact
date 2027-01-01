package seampact

import (
	"fmt"
	"net/url"
	"slices"
	"strconv"
	"strings"
)

// VersionETag is the version of an item as a strong entity tag, which its next write sends back in If-Match. The name
// is the member of the item that holds the version. The error is an unexpected one: a version that is neither a safe
// integer nor a text a tag can hold. For generated code.
func VersionETag(name string, version any) (string, error) {
	value, err := jsonValueOf(version)
	if err != nil {
		return "", fmt.Errorf("the version %q of the handler's item: %w", name, err)
	}

	text, isTag := tagText(value)
	if !isTag {
		return "", fmt.Errorf(
			"the handler answered an item whose version %q is no safe integer and no text an entity tag can hold, so its ETag cannot be written",
			name,
		)
	}

	return `"` + text + `"`, nil
}

// SuccessorLink is the Link of a deprecated operation to its successor, whose path, as /v2/tasks/{taskId}, takes the
// path parameters of the request. Its error is an unexpected one.
func (x *Exchange) SuccessorLink(path, relation string) (string, error) {
	// Step 1 of the check order has matched the path and read its parameters as UTF-8.
	sent, _ := matchPath(x.operation.Request.Template, x.request.ReceivedPath)

	var target strings.Builder

	rest := path

	for {
		before, afterBrace, isParameter := strings.Cut(rest, "{")
		target.WriteString(before)

		if !isParameter {
			return fmt.Sprintf(`<%s>; rel="%s"`, target.String(), relation), nil
		}

		name, after, _ := strings.Cut(afterBrace, "}")

		position := slices.IndexFunc(sent, func(each rawParameter) bool { return each.name == name })
		if position < 0 {
			return "", fmt.Errorf(
				"the successor path %q of operation %q names the parameter %q, which its request has not; run seampact generate again",
				path, x.operation.ID, name,
			)
		}

		text, _ := decodePathText(sent[position].encoded)
		target.WriteString(encodedSegment(text))

		rest = after
	}
}

// encodedSegment escapes every byte but the unreserved ones of RFC 3986, so a value never breaks out of its segment nor
// of the link.
func encodedSegment(text string) string {
	return strings.ReplaceAll(url.QueryEscape(text), "+", "%20")
}

func tagText(version jsonValue) (string, bool) {
	switch version.kind {
	case kindText:
		return version.text, !strings.ContainsFunc(version.text, isOutsideTag)
	case kindNumber:
		integer, isWhole := version.Int64()

		return strconv.FormatInt(integer, 10), isWhole && -maxSafeInteger <= integer && integer <= maxSafeInteger
	default:
		return "", false
	}
}

// isOutsideTag follows RFC 9110, section 8.8.3: a tag holds the visible ASCII characters but the quote.
func isOutsideTag(character rune) bool {
	return character <= ' ' || character > '~' || character == '"'
}
