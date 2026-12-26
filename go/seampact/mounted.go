package seampact

import (
	"net/http"
	"slices"
	"strings"
)

// Mounted is the apis checked on one engine. For adapters.
type Mounted struct{ apis []*API }

// MethodsAt gives, sorted, the methods the apis serve on a path as received, none when no template matches it.
func (m Mounted) MethodsAt(escapedPath string) []string {
	var methods []string

	for _, api := range m.apis {
		for _, operation := range api.operationsAt(escapedPath) {
			methods = append(methods, operation.servedMethods()...)
		}
	}

	slices.Sort(methods)

	return slices.Compact(methods)
}

// Answers tells whether an api answers for a path nothing serves: the path is under its base paths, and under those
// of no other api of the engine.
func (m Mounted) Answers(api *API, escapedPath string) bool {
	isShared := slices.ContainsFunc(m.apis, func(each *API) bool { return each != api && each.owns(escapedPath) })

	return api.owns(escapedPath) && !isShared
}

// Matches tells whether a path as received is one of the api's, whatever the method. For adapters.
func (a *API) Matches(escapedPath string) bool { return len(a.operationsAt(escapedPath)) > 0 }

// MountedUnder tells whether the prefix of a group starts every base path, cut at a segment. The adapter's write gives
// a contract path as its framework writes it, as the prefix is. For adapters.
func (a *API) MountedUnder(prefix string, write func(contractPath string) string) bool {
	return !slices.ContainsFunc(a.BasePaths, func(base string) bool { return !isUnder(write(base), prefix) })
}

func (a *API) owns(escapedPath string) bool {
	return slices.ContainsFunc(a.BasePaths, func(base string) bool { return isUnder(escapedPath, base) })
}

func (a *API) operationsAt(escapedPath string) []*Operation {
	var operations []*Operation

	for _, operation := range a.Operations {
		if _, matches := matchPath(operation.Request.Template, escapedPath); matches {
			operations = append(operations, operation)
		}
	}

	return operations
}

// servedMethods counts the HEAD an adapter registers beside each GET.
func (o *Operation) servedMethods() []string {
	if o.Method == http.MethodGet {
		return []string{http.MethodGet, http.MethodHead}
	}

	return []string{o.Method}
}

// isUnder tells whether a path is a prefix or goes on after it, cut at a segment. Both "" and "/" are the root.
func isUnder(path, prefix string) bool {
	rest, startsWell := strings.CutPrefix(path, strings.TrimSuffix(prefix, "/"))

	return startsWell && (rest == "" || rest[0] == '/')
}
