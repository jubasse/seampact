### Spike

The facts of "Context" come from probes of each framework alone. A throwaway module outside the repository gave:

| Case | Result |
|---|---|
| the registration, handler, type, error and hook samples, as first written, against echo v5.4.7 and v5.5.0; gin's `Router` interface and engine settings against v1.12.0 | `go vet` passes |
| an app route registered on echo over a contract route | replaced; its `RouteInfo.Name` changed |
| `errors.As` to `ContractError` on a value and on a pointer | both match |
| a package that does not type-check under `__generated__/` | `go vet ./...` passes without seeing it; importing a valid one works |
| the four module paths tagged `go/<module>/v2.0.0-trial.1` on one commit of the GitHub repository, fetched without the public proxy, the tags deleted since | `go get` resolves the four, and a program that imports the three adapters builds against the core |

Probed later, outside the repository, on Go 1.27.2, gin v1.12.0 and echo v5:

| Case | Result |
|---|---|
| `slog.NewJSONHandler` on a struct holding a value with `LogValue` | writes the secret; the text handler prints the redaction |
| a type switch on result values, given a pointer | takes the default arm |
| gin with `RedirectTrailingSlash` off and `RedirectFixedPath` on, `/v1/tasks/7/` and `/v1//tasks/7` | 301 |
| `c.RouteInfo().Path` on echo | empty on the router's own 404 and 405, set on an app route |

go-1's compile check, outside the repository, on Go 1.27.2 with `-race`:

| Case | Result |
|---|---|
| generated-style checks over a tree read from `encoding/json/v2` tokens, a union nested in an array of its own type | every issue in one pass, with its pointer; checking and converting are one walk |
| a sealed union decoded by its tag, absent and null told apart, then encoded through `MarshalJSONTo` on each arm | the same text comes back |
| `1.0`, `1e2`, 2^53 + 1, `1e999999999` and `1e-999999999` read as `int64` | exact, or refused as `type` |
| the canonical text and digest of each `canonical` case of `fixtures/vectors/digests.json` | equal |
| `gzip` in several members, cut, or followed by stray bytes, `deflate`, `br`, a body already decoded, each read one byte at a time | as "Body" says |

A hand-written boundary for `createTask`, `getTask` and `payments`, served by `net/http` on echo v5.4.7 and v5.5.0, with every request body sent in chunks of one byte:

| Case | Result |
|---|---|
| `HEAD` and `GET` on `getTask`, with and without `AutoHandleHEAD` | 200 twice, the same `Content-Type` and `Content-Length`, one handler call each |
| an app route over the contract's `GET` or `HEAD` | `Check` refuses it |
| a gzip body behind `Decompress`, on `createTask` and on signed `payments` | the malformed-body 400; the log names the middleware; no hook runs |
| the same on `payments`, with `Content-Encoding` removed as gin does | 204; 401 when one byte differs |
| a hook that writes a body, a status or a flush, behind no middleware, `Recover`, `Gzip` with and without `MinLength`, `ContextTimeout` and `http.TimeoutHandler` | the hook's reply alone, one report; `Committed` stays false in three `Gzip` cases; no flush under `http.TimeoutHandler`, which has none |
| a middleware that writes and calls `next`, behind the same | seen, but for `Gzip` with `MinLength`: an empty, cut 200 |
| `http.ErrAbortHandler` and another panic in the handler, behind the same | the connection ends; `api.internal`; the claim is released both times |
| a handler that outlives `ContextTimeout` | `api.internal`, one report, the claim released |
| a handler of echo alone that outlives `http.TimeoutHandler` | a data race on echo's pooled context |

The same boundary on gin v1.12.0:

| Case | Result |
|---|---|
| three apis on one engine, two under one base path, and an app route under it, built with `-race`, without it, with `-gcflags=all=-l`, with `-trimpath -ldflags="-s -w"` and with `-cover` | `Check` accepts the apis and refuses the app route alone, a method value included |
| a contract route refused over an app's same route, another parameter name or a catch-all | one error per route; the app's routes and the other operations still serve |
| `createTask` and signed `payments` behind the decompression of `gin-contrib/gzip` v1.2.11, alone and with its compression | the answers of an uncompressed request; 401 when one byte differs or the signature covers the compressed bytes; a cut stream is the malformed-body 400, a decoded body over the limit the 413 |
| 5000 random sets of eight routes, about 14,500 conflicts recovered, each set compared with an engine that never met its refused routes | the same `Routes()` and the same answers; with malformed parameter names too, other answers and panics while serving |
| a hook that writes a body, a refusal, a status or a flush, behind eleven stacks of `Recovery`, `gin-contrib/gzip` v1.2.11 with and without a minimum length, and `gin-contrib/timeout` v1.2.6 | the answer of a bare gin route that does the same, one report; `Written` alone misses it behind `gzip` with a minimum length and behind `timeout` |
| a middleware that writes and calls `Next`, behind the same | seen, but for the two cases of "Replies and errors" |
| replies of 100 and 5000 bytes, a refusal, a 204 and a `HEAD`, behind the same | whole, and compressed ones decode; `timeout` inside `gzip` loses the long one, on gin alone too |
| `http.ErrAbortHandler` in the handler, always raised again | the connection ends without `Recovery`; an empty 200 with it |
| the same, answered while nothing is written | `api.internal` behind every stack; the claim is released |
| the same after a hook wrote, raised again | the result of a bare gin route that does the same: the connection ends without `Recovery`, a 200 that looks whole with it |
| an unknown path, another method, a trailing, double or percent-encoded slash, with each of `UseRawPath`, `UseEscapedPath` and `RemoveExtraSlash` | the contract's 404 under the base path, the app's own 404 or 405 elsewhere; no handler runs |
| two parameter names at one position, a static `:`, three apis whose `NoRoute` are chained | each operation gets the contract's names; each api answers its own 404, and a base path that two claim goes to `next` |
| a handler that waits for the deadline of `timeout`; one that ignores it, then a retry | the middleware's 408; the retry gets the kept 201, one handler call |
| 8000 concurrent replies within 1 ms of that deadline | a whole 201 or a whole 408, no report, no data race |

What app middleware, catch-all routes and groups change, on echo v5.4.7 and v5.5.0 and on gin v1.12.0, with `-race`:

| Case | Result |
|---|---|
| a value put in the request's context by app middleware, another by a hook | both reach the rule and the handler |
| a hook that cancels the context it leaves, then an error | the error is reported |
| a body over an app's limit, with a declared length and in chunks: `http.MaxBytesReader` on both, `http.MaxBytesHandler` on gin; echo's `BodyLimit` in chunks or behind `gzip` | the contract's 413 |
| echo's `BodyLimit` with a declared length; `gin-contrib/size` v1.0.2 | echo's own 413; its own 413, one report |
| on echo, `GET /*`, `Any /*`, `/:page`, `/:a/:b`, `RouteNotFound /*` and a group's catch-all, added before or after `Register` | the contract's 404 on an unserved path under the base path, the app's page elsewhere |
| on echo, an unserved method, `OPTIONS` and an unknown path, two apis under one base path, with and without a catch-all | the status, body and `Allow` of echo alone: 405, 204 and 404 |
| the same behind the wrapper of an api alone on its base path | the contract's 404; the 204 with `Allow` |
| on echo, a served method that an engine matching the decoded path sends to the 404 route | 404 |
| `middleware.Static` with `HTML5: true`; the same with a `Skipper` for the base path | the page, 200, on a contract path; the contract's 404 |
| a preflight behind echo's `middleware.CORS` in `e.Use` | its 204 |
| a contract under `/api/v1` through a group `/api`, `/api/v1`, one without a prefix, one whose prefix holds a colon | served, behind the group's middleware |
| the same through `/ap`, `/other`, `/:tenant` and `/api/`; on echo, a prefix that is not the group's | refused; refused from the path `AddRoute` returns |
| `Group.Use` after `RegisterGroup` on the base path | `Check` refuses it |
| `Options.Middleware` | asked once per operation; the order is app, group, operation, boundary, on `HEAD` too; its error with the status 429 gets the api's format on echo, its own reply leaves on gin |
| 50 checked engines, dropped | all freed |

`createTask`, `getTask` and `payments` on Laravel Go (`go.laravel.com` v0.5.0, its latest release), with the same core, unchanged, and the same generated files but for the context type and the adapter:

| Case | Result |
|---|---|
| the api listed as a `laravel.Package` in `Options.Packages`, called through `net/http` and through `laraveltest` | the contract's answers: the 201 and its replay, every issue at once, 401, 413 over Laravel's own body limit, 415, `gzip`, signed `payments`, `HEAD` beside `GET` |
| `http.ErrAbortHandler` raised in a handler of Laravel alone | the process exits |
| the same through the boundary, which returns a reply that raises it when Laravel writes, with the default timeout, another one and none | the connection ends, the claim is released, the next request is served |
| a handler that outlives the route's timeout, then a retry | Laravel's 503, in its own format; the retry gets the kept 201, one handler call |
| an app route on a contract route's shape; a more specific one; another one under the base path; a prefix on the router | the first stops the start; `Check` refuses the others, and a contract request answers `api.internal` |
| an unknown path, another method, a trailing or percent-encoded slash, two apis, an app with a fallback page | the contract's 404 under each base path, the app's own answers elsewhere |
| `GET /v1//channels` in an app with a fallback at its root; `OPTIONS` on a contract path | the app's page; Laravel's 200 with `Allow` |
| `Precognition: true`; `X-HTTP-Method-Override: DELETE` on a `POST` | served as without it; routed as a `DELETE`, by a middleware the app can remove |
| `net/http` compression around the contract's routes and around the app; one api value in two apps | whole replies; each app has its own check |

The validator helper, on validator v10.30.6, with types shaped as the generated ones:

| Case | Result |
|---|---|
| the namespaces validator gives with a `json` tag name function | an embedded struct's name is in them; the member `a.b` reads as two; the map key `x].city[z` reads as a nested member |
| pointers of nested, embedded and optional structs, a union, items of lists, a generic type, headers, and map keys holding `.`, `[`, `]`, `/`, `~` or nothing, with and without a tag name function | the wire's |
| a member with `json:"-"`, a map whose keys are no strings, two keys that read alike | the nearest parent's pointer |
| about 550,000 random pairs of map keys in nested maps | the right pointer, or the map's when a key holds `]` |
| `StructLevel.ReportError` with the wire name, the Go name or both; a list body through `Var` | the wire's |
| no error, a wrapped one, another one, one joined with another, another struct's | none; violations; the last three stay errors |
| 100,000 refused keys; one key of a million bytes made of `].` | under 1 ms each |
| `omitnil` on a `seampact.Optional` whose `ValidatorValue` returns a bare nil, then a nil pointer | refused; skipped |
| a rule on `createTask` served by echo v5.4.7 and v5.5.0, then the corrected body under the same key | 400 with `app.alphanum` on `/title` and `app.max` on `/effort`, the handler not called; 201 |

`govulncheck` v1.11.0 on the adapter modules alone:

| Case | Result |
|---|---|
| the gin adapter with gin v1.12.0's own minimums, on Go 1.27.2 | affected by 7 advisories: 5 in `x/net` v0.51.0, one of them in Go's own copy too, 1 in `quic-go` v0.59.0, 1 in `net/http` alone; those of `x/crypto` v0.48.0 are not reached |
| the same with the versions of "Runtime modules", or `x/net` v0.65.0, `x/crypto` v0.62.0 and `quic-go` v0.67.0, on Go 1.27.5 | none, called or not |
| the latter on Go 1.27.2 | 3, all in the standard library, `encoding/json/v2` included; fixed by Go 1.27.5 |
| the echo adapter with echo v5.4.7, on Go 1.27.5 | none |
| the validator helper with validator v10.30.6's own minimums, on Go 1.27.5 | none reached |
| the gin tests of this section with `x/net` v0.64.0 and `quic-go` v0.60.0, then with the latest versions, on Go 1.27.5 | pass |

For the guides, facts of the frameworks that change nothing in the generated code:

- echo: `ContextTimeout` for timeouts, not `http.TimeoutHandler` through `echo.WrapMiddleware`. Once that one expires, the handler still runs on a context that echo has given to another request, with or without a contract route.
- gin: `gin-contrib/gzip` after `gin-contrib/timeout`. The other order loses compressed replies, without any boundary too.
- gin: `gin.Recovery`, which `gin.Default` installs, swallows `http.ErrAbortHandler`, so it hides a cut connection once a hook or a middleware has written, as it does on a gin route of the app. `gin-contrib/timeout` answers that panic's stack in debug mode.
- echo, behind a decompression middleware: a compressed request gets the malformed-body 400, and a stream the middleware cannot open gets echo's own 500. v5.5.0 decodes `x-gzip` too, v5.4.7 does not.
- gin, behind the decompression of `gin-contrib/gzip`: it answers some requests itself, without a body, 415 for `x-gzip` or any coding but `gzip`, 400 for a body without the gzip header, an empty one included.
