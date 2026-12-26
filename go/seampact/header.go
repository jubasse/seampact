package seampact

import (
	"net/http"
	"strings"
)

// decodeHeaders gives the declared headers by their lower-case name. The others are ignored: clients and proxies add
// their own.
func decodeHeaders(declared []Parameter, header http.Header) Value {
	headers := Value{kind: kindObject}

	for _, parameter := range declared {
		text, isSent := headerText(header, parameter.Name)
		if !isSent {
			continue
		}

		value := parameter.decode(text, func(item string) string { return item })
		headers.members = append(headers.members, member{name: parameter.Name, value: value})
	}

	return headers
}

// headerText joins the values of a header, each byte read as Latin-1, as Node reads them: the request fingerprints of
// the two servers have to agree.
func headerText(header http.Header, name string) (string, bool) {
	values := header.Values(name)
	joined := strings.Join(values, ", ")

	var text strings.Builder

	for position := range len(joined) {
		text.WriteRune(rune(joined[position]))
	}

	return text.String(), len(values) > 0
}
