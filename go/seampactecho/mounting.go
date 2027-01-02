package seampactecho

import (
	"errors"
	"fmt"
	"strings"

	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

// Register adds one echo route per operation, HEAD beside each GET, and the 404 of each base path.
func (b *Boundary) Register(router Router) error { return b.RegisterGroup("", router) }

// RegisterGroup does the same on a group, whose whole prefix the app states since echo does not expose it.
func (b *Boundary) RegisterGroup(prefix string, group Router) error {
	if b.isRegistered {
		return fmt.Errorf("api %q is already registered: call Register or RegisterGroup once", b.api.ID)
	}

	if err := refusePrefix(b.api, prefix); err != nil {
		return err
	}

	b.isRegistered = true

	mounting := &mounting{api: b.api, group: group, prefix: prefix}

	for _, route := range b.routes {
		b.addOperation(mounting, route)
	}

	for _, path := range notFoundPaths(b.api) {
		mounting.add(echo.Route{Method: echo.RouteNotFound, Path: path, Name: notFoundName(b.api), Handler: answerUnserved})
	}

	return mounting.err()
}

func (b *Boundary) addOperation(mounting *mounting, route Route) {
	operation := route.Operation
	handler := b.handler(route)
	middleware := b.middlewareOf(operation.ID)

	for _, path := range echoPaths(operation.Request.Template) {
		for _, method := range methodsOf(operation) {
			mounting.add(echo.Route{
				Method: method, Path: path, Name: operationName(b.api, operation), Handler: handler, Middlewares: middleware,
			})
		}
	}
}

func (b *Boundary) middlewareOf(operation string) []echo.MiddlewareFunc {
	if b.settings.Middleware == nil {
		return nil
	}

	return b.settings.Middleware(operation)
}

func refusePrefix(api *seampact.API, prefix string) error {
	startsReceived := api.MountedUnder(prefix, receivedPath)
	startsDecoded := api.MountedUnder(prefix, decodedPath)

	switch {
	case startsReceived && startsDecoded:
		return nil
	case startsReceived || startsDecoded:
		return fmt.Errorf(
			"api %q: the group prefix %q holds a text that echo matches both encoded and decoded, and a group has one of them: "+
				"call Register on the engine, or RegisterGroup on a group whose prefix ends before that text", api.ID, prefix)
	default:
		return fmt.Errorf(
			"api %q: the group prefix %q does not start the contract's base paths %q: set 'mount' to that prefix in the target "+
				"entry of seampact.config.yaml, then run seampact generate again, or register on another group",
			api.ID, prefix, api.BasePaths)
	}
}

// mounting adds routes, written with their final path, through a group that has a prefix.
type mounting struct {
	api       *seampact.API
	group     Router
	prefix    string
	problems  []error
	misplaced error
}

func (m *mounting) add(route echo.Route) {
	// Every other route would be misplaced too.
	if m.misplaced != nil {
		return
	}

	final := route.Path
	route.Path = strings.TrimPrefix(final, m.prefix)

	info, err := m.group.AddRoute(route)

	switch {
	case err != nil:
		m.problems = append(m.problems, fmt.Errorf("api %q: %s %s: %w", m.api.ID, route.Method, final, err))
	case withSlash(info.Path) != final:
		m.misplaced = fmt.Errorf(
			"api %q: %s is served at %s by this group: give RegisterGroup the whole prefix of the group, or set 'mount' to it in "+
				"the target entry of seampact.config.yaml", m.api.ID, final, info.Path)
	}
}

func (m *mounting) err() error { return errors.Join(append(m.problems, m.misplaced)...) }
