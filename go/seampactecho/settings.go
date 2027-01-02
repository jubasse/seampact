package seampactecho

import (
	"github.com/jubasse/seampact/go/seampact"
	"github.com/labstack/echo/v5"
)

// UnexpectedError receives an error the contract does not know. For generated code.
type UnexpectedError func(c *echo.Context, err error, failure seampact.Failure)

// Settings are the options of the adapter; the generated Options carry them. For generated code.
type Settings struct {
	// OnUnexpectedError receives what is logged through slog when it is nil.
	OnUnexpectedError UnexpectedError
	// Middleware gives the middleware of one operation, placed just outside its boundary; nil is none.
	Middleware func(operation string) []echo.MiddlewareFunc
}
