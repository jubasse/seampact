package seampactecho

import (
	"strings"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

const routeNamePrefix = "seampact."

func operationName(api *seampact.API, operation *seampact.Operation) string {
	return routeNamePrefix + api.ID + "." + operation.ID
}

// notFoundName may be the name of an operation too: the method of the route tells them apart.
func notFoundName(api *seampact.API) string { return routeNamePrefix + api.ID + ".notFound" }

func isOfSeampact(route echo.RouteInfo) bool { return strings.HasPrefix(route.Name, routeNamePrefix) }
