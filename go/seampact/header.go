package seampact

import (
	"net/http"
	"strings"
)

// decodeHeaders gives the declared headers by their lower-case name. The others are ignored: clients and proxies add
// their own.
func decodeHeaders(declared []Parameter, header http.Header) jsonValue {
	headers := jsonValue{kind: kindObject}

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

// headerText joins the values of a header.
func headerText(header http.Header, name string) (string, bool) {
	values := header.Values(name)

	return latin1Text(strings.Join(values, ", ")), len(values) > 0
}

// latin1Text reads each byte as Latin-1, as Node reads a header: the request fingerprints of the two servers have to
// agree.
func latin1Text(sent string) string {
	var text strings.Builder

	for position := range len(sent) {
		text.WriteRune(rune(sent[position]))
	}

	return text.String()
}
