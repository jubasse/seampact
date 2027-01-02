package seampactecho

import (
	"errors"
	"fmt"
	"slices"
	"strings"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

// Check refuses, in one error, a contract route this engine lacks or the app replaced, and an app route the contract's
// config does not allow. The api answers its 500 until Check has passed, so it runs once every route is added.
func (b *Boundary) Check(engine *echo.Echo) error {
	routes := mountedRoutes{api: b.api, routes: engine.Router().Routes()}

	replaced, problems := routes.findReplaced()
	problems = append(problems, b.api.CheckRoutes(routes.ofTheApp(replaced)))

	if err := errors.Join(problems...); err != nil {
		return err
	}

	checkedApis.Add(engine, b.api)
	b.checked.Store(true)

	return nil
}

// mountedRoutes are the routes of an engine, as the Check of one api reads them.
type mountedRoutes struct {
	api    *seampact.API
	routes echo.Routes
}

// findReplaced compares each route of the contract with the engine's. It gives the app routes that took the place of
// one, and the problems.
func (m mountedRoutes) findReplaced() ([]echo.RouteInfo, []error) {
	var (
		absent   []string
		replaced []echo.RouteInfo
		problems []error
	)

	for _, operation := range m.api.Operations {
		isAbsent, others := m.compare(methodsOf(operation), echoPaths(operation.Request.Template), operationName(m.api, operation))

		switch {
		case len(others) > 0:
			replaced = append(replaced, others...)
			problems = append(problems, fmt.Errorf(
				"api %q: the operation %q was replaced by another route of its path: %s; remove that route",
				m.api.ID, operation.ID, namesOf(others)))
		case isAbsent:
			absent = append(absent, fmt.Sprintf("%q", operation.ID))
		}
	}

	if len(absent) > 0 {
		return replaced, append(problems, fmt.Errorf(
			"api %q: this engine does not serve the operations %s: call Register on it before Check, and handle its error",
			m.api.ID, strings.Join(absent, ", ")))
	}

	return replaced, append(problems, m.checkNotFoundRoutes())
}

// checkNotFoundRoutes lets the 404 route of another seampact api stand on a shared base path: both answer alike.
func (m mountedRoutes) checkNotFoundRoutes() error {
	isAbsent, others := m.compare([]string{echo.RouteNotFound}, notFoundPaths(m.api), notFoundName(m.api))
	others = slices.DeleteFunc(others, isOfSeampact)

	switch {
	case len(others) > 0:
		return fmt.Errorf(
			"api %q: its 404 was replaced on %s: call Group.Use before RegisterGroup, and remove a RouteNotFound route of the app there",
			m.api.ID, strings.Join(pathsOf(others), ", "))
	case isAbsent && len(m.api.Operations) == 0:
		return fmt.Errorf("api %q: this engine does not serve it: call Register on it before Check, and handle its error", m.api.ID)
	default:
		return nil
	}
}

// compare looks for the routes a registration adds under one name. It tells whether one has no route at all, and gives
// the routes that stand in the same place under another name: echo keeps the handler of the last one added.
func (m mountedRoutes) compare(methods, paths []string, name string) (isAbsent bool, others []echo.RouteInfo) {
	for _, place := range placesOf(paths) {
		for _, method := range methods {
			isFound := false

			for _, route := range m.routes {
				if route.Method != method || placeOf(route.Path) != place {
					continue
				}

				isFound = true

				if route.Name != name {
					others = append(others, route)
				}
			}

			isAbsent = isAbsent || !isFound
		}
	}

	return isAbsent, others
}

// placesOf names each place once: the decoded route of a text with a brace stands in the place of the received one.
func placesOf(paths []string) []string {
	var places []string

	for _, path := range paths {
		if place := placeOf(path); !slices.Contains(places, place) {
			places = append(places, place)
		}
	}

	return places
}

// ofTheApp gives the routes that are no api's, a 404 route being none. Those already reported are left out, and, unless
// every route is checked, those that the 404 routes of the api keep from its base paths.
func (m mountedRoutes) ofTheApp(reported []echo.RouteInfo) []seampact.FrameworkRoute {
	var routes []seampact.FrameworkRoute

	for _, route := range m.routes {
		isReported := slices.ContainsFunc(reported, func(each echo.RouteInfo) bool {
			return each.Method == route.Method && each.Path == route.Path
		})

		if isReported || isOfSeampact(route) || route.Method == echo.RouteNotFound {
			continue
		}

		if m.api.FrameworkRouteCheck == seampact.FrameworkRoutesUnderBasePaths && !m.canAnswerUnderABasePath(route) {
			continue
		}

		routes = append(routes, seampact.FrameworkRoute{Method: methodOf(route), Path: frameworkPath(route.Path)})
	}

	return routes
}

// canAnswerUnderABasePath tells whether echo can choose a route there. It prefers a text to a parameter or a catch-all,
// so one of these in place of the base path loses to the api's 404 route; except on the base path itself, where a route
// of another method makes echo go on looking.
func (m mountedRoutes) canAnswerUnderABasePath(route echo.RouteInfo) bool {
	path := withSlash(route.Path)

	for _, notFoundPath := range notFoundPaths(m.api) {
		if below, isCatchAll := strings.CutSuffix(notFoundPath, "*"); isCatchAll {
			if strings.HasPrefix(path, below) {
				return true
			}

			continue
		}

		if path == notFoundPath || m.isPassedBy(notFoundPath, route.Method) {
			return true
		}
	}

	return false
}

// isPassedBy tells whether a path has routes, none of them for this method.
func (m mountedRoutes) isPassedBy(path, method string) bool {
	hasRoutes := false

	for _, route := range m.routes {
		if route.Method == echo.RouteNotFound || placeOf(route.Path) != placeOf(path) {
			continue
		}

		if route.Method == method || route.Method == echo.RouteAny {
			return false
		}

		hasRoutes = true
	}

	return hasRoutes
}

func methodOf(route echo.RouteInfo) string {
	if route.Method == echo.RouteAny {
		return ""
	}

	return route.Method
}

func namesOf(routes []echo.RouteInfo) string {
	names := make([]string, 0, len(routes))
	for _, route := range routes {
		names = append(names, "'"+route.Method+" "+route.Path+"'")
	}

	return strings.Join(names, ", ")
}

func pathsOf(routes []echo.RouteInfo) []string {
	paths := make([]string, 0, len(routes))
	for _, route := range routes {
		paths = append(paths, "'"+route.Path+"'")
	}

	return paths
}
