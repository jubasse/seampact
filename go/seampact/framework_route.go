package seampact

import (
	"fmt"
	"net/http"
	"slices"
	"strings"
)

// FrameworkRoute is a route of the app outside the contract, or an entry of the config's frameworkRoutes that allows
// some. For generated code and adapters.
type FrameworkRoute struct {
	// Method is in upper case, empty for every method. An entry for GET takes the HEAD beside it.
	Method string
	// Path of a route writes a parameter as {name} and one that takes the rest of the path as {*name}. Path of an
	// entry may be a pattern: * is one segment, ** any number, a * inside a segment any characters.
	Path string
}

// FrameworkRouteCheck is which of the app's routes Check reads. For generated code.
type FrameworkRouteCheck int

const (
	// FrameworkRoutesUnderBasePaths reads those that can serve a path under one of the api's base paths.
	FrameworkRoutesUnderBasePaths FrameworkRouteCheck = iota
	// FrameworkRoutesStrict reads every one.
	FrameworkRoutesStrict
	// FrameworkRoutesOff reads none.
	FrameworkRoutesOff
)

const (
	anySegments  = "**"
	star         = "*"
	catchAllMark = "{*"
)

// CheckRoutes refuses, in one error, the app's routes that the check reads and the contract's config does not allow.
// The adapter leaves out the routes of every seampact api. For adapters.
func (a *API) CheckRoutes(routes []FrameworkRoute) error {
	var unlisted []FrameworkRoute

	for _, route := range routes {
		if a.checks(route) && !a.allows(route) && !slices.Contains(unlisted, route) {
			unlisted = append(unlisted, route)
		}
	}

	var names []string

	for _, route := range unlisted {
		beside := FrameworkRoute{Method: http.MethodGet, Path: route.Path}
		if route.Method == http.MethodHead && slices.Contains(unlisted, beside) {
			continue
		}

		names = append(names, "'"+route.String()+"'")
	}

	if len(names) == 0 {
		return nil
	}

	return fmt.Errorf(
		"api %q: these app routes are outside the contract and not allow-listed: %s; allow-list each with a reason in the target "+
			"entry's 'frameworkRoutes' of seampact.config.yaml, then run seampact generate again, or remove the route",
		a.ID, strings.Join(names, ", "),
	)
}

// String is the route as Check names it.
func (r FrameworkRoute) String() string {
	if r.Method == "" {
		return "ALL " + r.Path
	}

	return r.Method + " " + r.Path
}

func (a *API) checks(route FrameworkRoute) bool {
	switch a.FrameworkRouteCheck {
	case FrameworkRoutesOff:
		return false
	case FrameworkRoutesStrict:
		return true
	default:
		segments := pathSegments(route.Path)

		return slices.ContainsFunc(a.BasePaths, func(base string) bool { return overlaps(segments, pathSegments(base)) })
	}
}

func (a *API) allows(route FrameworkRoute) bool {
	return slices.ContainsFunc(a.FrameworkRoutes, func(entry FrameworkRoute) bool { return entry.allows(route) })
}

func (r FrameworkRoute) allows(route FrameworkRoute) bool {
	followsMethod := r.Method == "" || r.Method == route.Method ||
		r.Method == http.MethodGet && route.Method == http.MethodHead

	return followsMethod && segmentsMatch(pathSegments(r.Path), pathSegments(route.Path))
}

// overlaps tells whether a route can serve a path at or under a base path.
func overlaps(route, base []string) bool {
	for index, wanted := range base {
		switch {
		case index == len(route):
			return false
		case strings.Contains(route[index], catchAllMark):
			return true
		case !strings.Contains(route[index], "{") && !isSameLiteral(route[index], wanted):
			return false
		}
	}

	return true
}

// isSameLiteral reads both percent-decoded and without case, since frameworks differ on these: a doubt is checked.
func isSameLiteral(one, other string) bool {
	oneText, _ := decodePathText(one)
	otherText, _ := decodePathText(other)

	return strings.EqualFold(oneText, otherText)
}

// segmentsMatch takes one step per pattern segment and never goes back, however many ** it has: ends[index] says that
// the pattern so far can end before the segment at that index.
func segmentsMatch(pattern, route []string) bool {
	ends := make([]bool, len(route)+1)
	ends[0] = true

	for _, wanted := range pattern {
		next := make([]bool, len(ends))

		for index := range ends {
			if wanted == anySegments {
				next[index] = ends[index] || index > 0 && next[index-1]
			} else {
				next[index] = index > 0 && ends[index-1] && segmentMatches(wanted, route[index-1])
			}
		}

		ends = next
	}

	return ends[len(route)]
}

// segmentMatches never takes a segment that stands for the rest of the path: only ** does.
func segmentMatches(pattern, segment string) bool {
	if strings.Contains(segment, catchAllMark) {
		return false
	}

	prefix, afterStar, hasStar := strings.Cut(pattern, star)
	if !hasStar {
		return pattern == segment
	}

	rest, startsWell := strings.CutPrefix(segment, prefix)
	middles := strings.Split(afterStar, star)
	last := len(middles) - 1

	rest, endsWell := strings.CutSuffix(rest, middles[last])

	return startsWell && endsWell && areInOrder(middles[:last], rest)
}

// areInOrder takes each text at its first place, which leaves the most room for the next.
func areInOrder(texts []string, within string) bool {
	for _, text := range texts {
		_, after, isFound := strings.Cut(within, text)
		if !isFound {
			return false
		}

		within = after
	}

	return true
}

func pathSegments(path string) []string {
	return strings.FieldsFunc(path, func(character rune) bool { return character == '/' })
}
