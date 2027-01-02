package seampactecho

import (
	"net/http"
	"slices"
	"strings"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

// checkedApis are the apis of each engine, which their 404 routes and their error wrappers read.
var checkedApis seampact.Engines[echo.Echo]

// notFoundPaths are the echo routes of the api's 404: each base path, and what is below it. Without them a catch-all of
// the app would answer there.
func notFoundPaths(api *seampact.API) []string {
	var paths []string

	for _, base := range api.BasePaths {
		for _, path := range echoPaths(strings.TrimSuffix(base, "/")) {
			paths = append(paths, withSlash(path), path+"/*")
		}
	}

	return paths
}

// answerUnserved gives back what a 404 route hides of echo's router: its 405 and its answer to OPTIONS.
func answerUnserved(c *echo.Context) error {
	method := c.Request().Method
	served := checkedApis.On(c.Echo()).MethodsAt(seampact.ReceivedPath(c.Request().URL))

	// A served method comes here when the router of the app reads the path otherwise than the contract.
	if len(served) == 0 || slices.Contains(served, method) {
		return echo.ErrNotFound
	}

	c.Response().Header().Set(echo.HeaderAllow, strings.Join(append([]string{http.MethodOptions}, served...), ", "))

	if method == http.MethodOptions {
		return c.NoContent(http.StatusNoContent)
	}

	return echo.ErrMethodNotAllowed
}
