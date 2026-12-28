package seampact

import (
	"context"
	"fmt"
	"log/slog"
	"os"
	"sync"
)

// maxLoggedOnce bounds the memory of an app that builds its names at run time.
const maxLoggedOnce = 100

// writeLog writes a line to the app's logger. A handler that panics loses that line, never the reply: the standard
// error then says so.
func writeLog(ctx context.Context, level slog.Level, message string, attributes ...any) {
	defer func() {
		if panicked := recover(); panicked != nil {
			fmt.Fprintf(os.Stderr, "seampact: the app's slog handler panicked: %v; it was given: %s\n", panicked, message)
		}
	}()

	slog.Log(ctx, level, message, attributes...)
}

func logUnexpected(ctx context.Context, err error, failure Failure) {
	writeLog(ctx, slog.LevelError, "seampact: unexpected error",
		"api", failure.API, "operation", failure.Operation, "error", err, "stack", string(failure.Stack))
}

// loggedPlace is what a line is about. The rule is empty for the whole operation.
type loggedPlace struct{ api, operation, rule string }

// onceLog remembers what is logged, so that a request does not write a line each time.
type onceLog struct {
	mutex sync.Mutex
	seen  map[loggedPlace]struct{}
}

func (l *onceLog) isFirst(place loggedPlace) bool {
	l.mutex.Lock()
	defer l.mutex.Unlock()

	if _, isSeen := l.seen[place]; isSeen || len(l.seen) >= maxLoggedOnce {
		return false
	}

	if l.seen == nil {
		l.seen = map[loggedPlace]struct{}{}
	}

	l.seen[place] = struct{}{}

	return true
}
