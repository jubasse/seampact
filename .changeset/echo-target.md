---
---

The new `echo` target writes the server boundary of a contract for echo v5 in Go (routes, request validation, access hooks, app input rules, idempotent retries, typed replies without the members the caller has no right to see, and lists served by pages), and refuses an app whose `go.mod` does not require its runtime.
