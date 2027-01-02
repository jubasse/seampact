package seampactecho

import "strings"

const (
	escapedColon = `\:`
	catchAll     = "{*rest}"
)

var literalBraces = strings.NewReplacer("{", "%7B", "}", "%7D")

// frameworkPath writes an echo path as the core reads the routes of an app: {name} is a parameter, {*rest} the rest.
func frameworkPath(path string) string {
	return rewritePath(path, func(name string) string { return "{" + name + "}" })
}

// placeOf is the same for two paths that echo keeps in one place, as /:id and /:other.
func placeOf(path string) string {
	return rewritePath(path, func(string) string { return "{}" })
}

func rewritePath(path string, writeParameter func(name string) string) string {
	var written strings.Builder

	rest := withSlash(path)

	for rest != "" {
		switch {
		case strings.HasPrefix(rest, escapedColon):
			written.WriteByte(':')

			rest = rest[len(escapedColon):]
		case rest[0] == ':':
			name := parameterName(rest[1:])
			written.WriteString(writeParameter(name))

			rest = rest[1+len(name):]
		case rest[0] == '*':
			return written.String() + catchAll
		default:
			written.WriteString(literalBraces.Replace(rest[:1]))

			rest = rest[1:]
		}
	}

	return written.String()
}

// parameterName ends at the next segment, or at the verb of /:name\:verb.
func parameterName(rest string) string {
	segment, _, _ := strings.Cut(rest, "/")
	name, _, _ := strings.Cut(segment, escapedColon)

	return name
}

// withSlash is what echo does to a path written without its first slash.
func withSlash(path string) string {
	if strings.HasPrefix(path, "/") {
		return path
	}

	return "/" + path
}
