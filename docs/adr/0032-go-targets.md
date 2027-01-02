# ADR 0032: The Go server targets, echo and gin

Status: accepted

## Context

Two targets, `echo` and `gin`, generate the server boundary of an api for a Go app. They share one design and one runtime core and differ in routing and wiring. ADR 0012 fixes what every server target owes, ADR 0016 the shared boundary rules, ADR 0025 the runtime packaging, ADR 0031 the binary and the target ids. What this ADR does not restate holds as they say.

Framework facts that shape the design (echo v5.5.0, gin v1.12.0, Go 1.27.2), each probed or read in the framework's source:

| Point | echo v5 | gin v1.12 |
|---|---|---|
| Handler | `func(*echo.Context) error`, one app-wide error handler | `func(*gin.Context)`, no error return and no central handler |
| Same method and path registered twice | the second silently replaces the first | panics |
| Parameter names at one position | free | one per method, else a panic |
| `/tasks/7/` on `/tasks/:id` | served, with the id `7/` | 301 or 307 before any middleware |
| Unserved method; `HEAD` on a `GET` route | 405; 405 | 404; 404, unless the engine sets `HandleMethodNotAllowed` |
| Parameter decoding | inconsistent: `a%20b` decoded, `a%2Fb%20c` raw | on the decoded path; `a%2Fb` is a 404 |
| Binding | accepts unknown, duplicate and case-variant members | the same, and ignores bytes after the first JSON value |
| Body limit | none by default | none |
| Context | pooled, reset after the request | pooled; as a `context.Context` it never cancels by default |

## Options

- **Handler signature**: the framework's context, or `context.Context` and a typed input. Choice: the second. Undeclared input and replies cannot leave the contract, a test needs no framework, and a pooled context is never handed out. Cost: a handler cannot read an undeclared header.
- **Replies**: through the framework's serializer and error handler, or written by the boundary. Choice: the boundary. echo's problem details drop the extension members (`issues`, `code`), gin has no error handler, and an app serializer could change the wire.
- **Validation**: struct tags with go-playground/validator, or generated checks. Choice: generated checks. The library sees the decoded struct, so presence, unknown members and wrong JSON types are already lost, and its `required` rejects `0`, `""` and `false`.
- **App rules**: the app's `*validator.Validate`, or a generated struct of typed functions. Choice: the struct. A rule found by type at run time hides a typo and cannot be listed; the compiler checks a field.
- **Runtime**: copied into the app, or published modules. Choice: published, for ADR 0025's reasons.
- **Entry point**: package functions, or a value built by `New`. Choice: the value. It holds the api's handlers, hooks and options, which package functions would keep in a global map keyed by engine. Only the list of the apis checked on an engine is process-wide ("Replies and errors").
- **Go floor**: 1.26 or 1.27. Choice: 1.27, whose stable `encoding/json/v2` refuses duplicate names and matches case-sensitively. 1.26 would need a strict JSON reader of our own to maintain and secure.

## Decisions

### Placement

The app keeps `main`, its engine and its middleware:

```go
e := echo.New()
e.Use(middleware.RequestID())

api, err := tasks.New(service, hooks, tasks.Options{IdempotencyStore: store})
if err != nil {
	log.Fatal(err)
}

if err := api.Register(e); err != nil {
	log.Fatal(err)
}

e.HTTPErrorHandler = api.ErrorHandler(e.HTTPErrorHandler)

if err := api.Check(e); err != nil {
	log.Fatal(err)
}
```

`New` checks the runtime version and the options. `Register` adds one framework route per operation, whose single handler runs every step in order: separate middlewares would let an app reorder them. `Check` runs last, once every app route is added.

On gin the wrappers are `NoRoute(next)` and `NoMethod(next)`, and the guide says to call `Use` before `Register`: gin applies a middleware only to the routes added after it.

### The generated tree

One package per api, plus its schemas, under the entry's `out`:

```text
internal/generated/server/tasks/
  api.go         New, Register, Check, the error wrappers, Options, the route list
  handlers.go    TasksEndpoints and the other interfaces, Handlers
  hooks.go       Hooks and its request types
  operations.go  inputs, results
  errors.go      one type per error code
  rules.go       InputRules
  contracts.go   what each operation declares to the runtime
  steps.go       the steps of each operation and the call of its handler
  reads.go       the decoding of the requests
  checks.go      the clones and the reply checks
  schemas/schemas.go
```

Schemas have their own package because a schema and an operation type may share a name: the reference contract has a schema `GetTasksBatchInput` beside the operation's.

The package name is the api's segments joined in lowercase (`tasks`, `tasksservice`); the option `package` renames it. A name that is a Go keyword, `main`, `_` or no Go identifier, as one that starts with a digit, is refused (`package.name.unsupported`). An app with its own `tasks` package imports this one under an alias.

The `go` command skips directories whose name starts with `_` or `.` in `./...`, so `go vet ./...` and `go test ./...` would never see the default `__generated__` (ADR 0011). A Go entry whose output path holds such an element, or `testdata` or `vendor`, is refused (`out.package.unsupported`), as is one an `ignore` line of `go.mod` covers (`config.go.output-ignored`); `seampact init` writes `outDir: internal/generated`.

Every file starts with the facts of ADR 0015's header in the wording Go tools recognise:

```go
// Code generated by seampact 2.1.0 (echo) from api "tasks". DO NOT EDIT.
```

### The public API

The core, beside the types shown where they are used below:

```go
type Failure struct {
	API, Operation string
	Stack          []byte // of a recovered panic
}

type ErrorDetail struct {
	API, Code    string
	Params       any // a generated struct, or nil
	RetryAfterMs int64
}

type Violation struct{ Rule, Pointer string }

type ResolvedScope struct {
	ID    string
	Value any
}

type StoredResponse struct {
	Status int
	Header http.Header
	Body   []byte
}

type ClaimID struct{ Key, Owner string }

type IdempotencyClaim struct {
	ID                     ClaimID
	Fingerprint, Operation string
	Lifetime               time.Duration
}

type IdempotencyBegin struct {
	State IdempotencyState // IdempotencyStarted, Running, Mismatch or Replay; the zero state is no answer
	Reply StoredResponse   // with IdempotencyReplay
}

func Some[T any](value T) Optional[T]
func Null[T any]() Optional[T]
func (o Optional[T]) Get() (T, bool) // false when absent or null
func (o Optional[T]) IsNull() bool
func (o Optional[T]) IsZero() bool // absent

func NewCredentials(valueByScheme map[string]string) Credentials // for the test of a hook
func (c Credentials) WithCSRFToken(token string) Credentials
func (c Credentials) Get(scheme string) (string, bool)
func (c Credentials) CSRFToken() (string, bool)
```

`Optional` reads and writes JSON in its three states, with `encoding/json` and `encoding/json/v2`.

The generated package, on echo:

```go
type OperationID string // OperationIDCreateTask and one constant per other operation

type Options struct {
	IdempotencyStore  seampact.IdempotencyStore
	InputRules        InputRules
	Middleware        func(operation OperationID) []echo.MiddlewareFunc
	OnUnexpectedError func(c *echo.Context, err error, failure seampact.Failure)
}

func New(handlers Handlers, hooks Hooks, options Options) (*API, error)

func (a *API) Register(router seampactecho.Router) error
func (a *API) RegisterGroup(prefix string, group seampactecho.Router) error
func (a *API) Check(engine *echo.Echo) error
func (a *API) ErrorHandler(next echo.HTTPErrorHandler) echo.HTTPErrorHandler
```

On gin, `Options` has gin's types and `AcceptPathRedirects bool`, and:

```go
func (a *API) Register(router seampactgin.Router) error // a prefixed group too: BasePath gives the prefix
func (a *API) Check(engine *gin.Engine) error
func (a *API) NoRoute(next gin.HandlerFunc) gin.HandlerFunc
func (a *API) NoMethod(next gin.HandlerFunc) gin.HandlerFunc
```

`Options` has no field for the client address: nothing reads it, since `generate` refuses a value read from `address`. The field comes with that form, in a minor.

A nil `next` is the framework's own answer. A struct may gain a field in a minor, so apps write keyed literals. An interface the app implements, `IdempotencyStore` first, gains no method inside a major: a new store ability is an optional interface the core looks for. `Handlers` and `Hooks` change with the contract alone.

What the core exports for adapters, and either of them for generated code, stands in the same package as the rest, and its comment says "For generated code" or "For adapters". These names may change in a minor: the version check of `New` keeps the generated code at its runtime's minor, so an upgrade regenerates it. A test holds the list of the names for apps and refuses any other name without one of these labels. No name is exported without a use.

### Handlers and types

`handlers.go`, one interface per resource (ADR 0007 `handlers: perResource`), all embedded in `Handlers`:

```go
type TasksEndpoints interface {
	CreateTask(ctx context.Context, in CreateTaskInput) (CreateTaskResult, error)
}

type Handlers interface {
	ChannelsEndpoints
	TasksEndpoints
}
```

A missing method does not compile. No `Unimplemented` struct is offered: it would turn that into a runtime 501. An app splits its implementation by embedding one struct per resource.

`operations.go`:

```go
type CreateTaskInput struct {
	Path      CreateTaskPath
	Headers   CreateTaskHeaders
	Body      schemas.CreateTask
	Principal schemas.UserPrincipal
	Scopes    CreateTaskScopes
}

type CreateTaskResult interface{ createTaskResult() (seampact.Reply, error) }

type CreateTaskResponse201 struct{ Body schemas.Task }

func (r CreateTaskResponse201) createTaskResult() (seampact.Reply, error) {
	return seampact.Reply{Status: 201, Body: r.Body}, r.check()
}
```

- The principal and the scopes are fields, not context values: the compiler checks them. The principal is a pointer on an optional-auth route (the interface itself when it has `variants`), nil for an anonymous caller.
- The result is a sealed interface even with one success, so adding a status renames nothing (ADR 0007). Its unexported method returns the reply, with the error of a value the contract does not allow, which is a 500, so a pointer works; a nil pointer is a nil result. A nil result without an error is a 500. The method takes the `*seampact.Exchange` of the request when the operation is deprecated with a successor: the `Link` to it holds the path parameters received.
- Record loaders ([ADR 0012](0012-access-hooks/01-one-neutral-typed-hook-per.md)) wait, as on the other servers: a handler loads its own record. `generate` cannot see what an app registers at run time, so a later release adds them through an entry key that names the resource types; an app without that key sees no change in its generated code.
- `ctx` is the context of the framework's request, never the gin context. It is read again before each rule, the handler and the claim, whose context the later store calls keep: a value that app middleware or a hook puts there, with `c.SetRequest(...)` on echo or `c.Request = ...` on gin, reaches them.

`schemas/schemas.go`:

```go
type Task struct {
	TaskID    string    `json:"taskId"`
	Title     string    `json:"title"`
	State     TaskState `json:"state"`
	Effort    *int64    `json:"effort,omitzero"`
	Version   int64     `json:"version"`
	CreatedAt time.Time `json:"createdAt"`
}
```

A required member is a plain field; an optional or a nullable one is a pointer; one that is both is `seampact.Optional[T]`, which tells absent, null and value apart. A list is `[]T` and a map `map[string]T`. An optional one keeps that type, nil when absent and empty when empty; a nullable one is a pointer, since a nil list is written `[]` and a nil map `{}`. A `number` is a `float64`, a boolean a `bool`, an enum a string type with one constant per value, opaque JSON a `jsontext.Value`. Integers are `int64`, never read through `float64`. Lengths count code points, and patterns are ADR 0003's portable subset, run by `regexp`. A date-time is a `time.Time`; any other format stays a checked `string`. A union is a sealed interface; an optional or a nullable one is the interface itself, nil when absent, and one that is both stays `Optional`.

- Each variant of a union has a wrapper named after the union, then the variant, then `Variant` (`NoticeAssignedVariant`), with one field `Value` that holds the variant's schema. The wrapper alone implements the interface and writes the tag, since the same schema may be used outside the union, or in another one.
- Opaque JSON holds `null` itself, so an optional or a nullable one stays a `jsontext.Value`, nil when absent.
- In an object that leads back to itself, a member that is optional and nullable is `seampact.Optional[*T]`: a Go struct cannot hold itself.
- An optional date-time has the tag option `omitempty`, every other optional member `omitzero`, which would leave out a pointer to `0001-01-01T00:00:00Z`.
- A deprecated declaration or member ends its comment with "Deprecated.", as in Rust, not with a `Deprecated: ` paragraph, which `staticcheck` would report inside the generated code.

The redacted values are those of ADR 0023 [Redaction](0023-laravel-target/09-redaction.md). Every generated type that reaches one, through any depth, prints it `[redacted]` through `Format`, `String`, `GoString` and `LogValue`: operation inputs, results and hook requests included, since slog's JSON handler marshals a nested value without calling its `LogValue`. In an operation input, the principal, the scopes and a signed body are `[redacted]` as a whole, and an error whose parameters reach a redacted value prints its code alone; under `%#v` or `%d`, `fmt` still shows such a value behind an unexported field, that of an error wrapped with `%w` included, since it calls no method there. `json.Marshal` does not redact, nor does that handler on an app struct that holds such a value, and the guide says so. `Format` is there because a verb such as `%d` does not ask for `String`. `LogValue` gives the members under their wire names, a variant's tag first; a list or a pointer that leads to a redacted value is logged as its text, since `slog` would ask no item of a list and report a panic for a nil pointer.

### Errors

One value type per code, returned as `error` and found through `%w` wrapping:

```go
type APIForbiddenError struct{ Params schemas.APIForbiddenParams }

func (e APIForbiddenError) Error() string { return "api.forbidden" }

func (e APIForbiddenError) ContractError() seampact.ErrorDetail {
	return seampact.ErrorDetail{API: "tasks", Code: "api.forbidden", Params: e.Params}
}
```

The boundary looks for the `seampact.ContractError` interface, so a value and a pointer both match. A code the operation does not list, or another api's error, is a 500: `error` as a return type cannot state the list. A third return value holding the operation's typed errors was rejected, since it breaks `if err != nil`.

### Hooks

`hooks.go` has one method per identity, right, rule and scope the kept operations use:

```go
type Hooks interface {
	AuthenticateUser(c *echo.Context, req AuthenticateUserRequest) (*schemas.UserPrincipal, error)
	DecideRightRoles(c *echo.Context, req DecideRightRolesRequest) (seampact.Decision, error)
	ResolveChannel(c *echo.Context, req ResolveChannelRequest) (*seampact.ResolvedScope, error)
}
```

- Hooks receive the framework's context, since app middleware leaves its session or token there.
- Every request starts with `Operation`, the generated `OperationID` of the operation called.
- The request of an identity, such as `AuthenticateUserRequest`, holds `Credentials`, read by scheme with the value of the CSRF header, or, for a signed identity, `RawBody`, the decompressed bytes the signature covers. An empty credential, a header, a bearer token or a cookie, counts as absent: an empty header never lifts the CSRF check of a cookie, and an empty cookie never asks for it.
- The request of a scope holds its `ID`, as the contract types it, the `Principal` and the scopes resolved before it.
- The request of a right holds the `Principal`, the `Params`, the `SubjectID` of a right on a resource, the resolved scopes and the `Purpose`: its zero value is the operation's requirement, any other the field the right guards.
- The request of a rule holds the `Principal`, the `Params`, the `Proof`, the throttle `Bucket`, whose zero `Limit` or `Window` means that the contract gives none, and the resolved scopes.
- A resolved scope is a field of its own name, as in `<Operation>Scopes`, so a scope may not take the name of another field, such as `principal`. A value that some of the operations that ask do not have is a pointer, or a nil list or interface. There is no `Principal` when only public operations ask.
- A request prints and logs its credentials, raw body, principal, proof and scopes as `[redacted]`.
- A right's method is `DecideRight<Name>` and a rule's `DecideRule<Name>`, so a right and a rule of one name do not clash.
- A missing hook does not compile, and two deciders cannot claim one name. A generic decider is an app function the methods call, so ADR 0012's overrides need no mechanism here.
- A denial is a declared error of the requirement. The zero `Decision` is `Undecided`, a nil principal or scope is no answer, and each without an error is a 500, as is any other error: nothing falls back to allow. A value and an error together, such as `Allow` with a denial, is a 500 too ([Failures inside hooks](0012-access-hooks/14-failures-inside-hooks.md)).
- `ResolvedScope` is not generic: the value a resolver attaches to a scope is an `any`, read with the core's `ScopeValue[T any](scope seampact.ResolvedScope) (T, bool)`; its `ID` is a string, and the typed id is in the input's `Path`. A type parameter would spread to `Hooks`, `Handlers` and `New`.
- The hook types live in the runtime core. Go interfaces are structural, so no separate hooks module is needed.

`Options.IdempotencyStore` is required when an operation is idempotent; `New` refuses its absence. `Options.OnUnexpectedError(c, err, failure)` is optional. Its default logs through `slog`, and so do the boundary's own messages. It is the only channel for an unknown error: adding it to gin's `c.Errors` too would report it twice.

### The check order

The steps are ADR 0012's. What each framework does to them:

| Step | In the generated handler | Where the framework interferes |
|---|---|---|
| 1. Transport | raw path match, exact media type, bounded read, decoding | the router answers first: 404 and 405, gin's path redirects. App middleware runs before the boundary |
| 2. Authenticate | `Hooks.Authenticate<Identity>`, over the raw body when signed | none: a signature covers the decoded bytes ([ADR 0013](0013-signed-webhooks.md)), so who decoded them changes nothing |
| 3 to 5. Principal, scopes, requirements | the generated id checks, then `Resolve<Scope>`, `DecideRight<Name>` and `DecideRule<Name>` | none |
| 6. Input | the version header, then every issue of the four parts at once, then the typed input | none: `Bind`, `ShouldBind`, `Validate` and `c.Param` are never called |
| 7, 8. Restricted fields, bindings | generated; the core answers the 403 of a member sent without its right | none |
| Idempotency | replay or claim | none; every store call outlives the request's context ("Idempotency") |
| 8b. App rules | `InputRules`, "App input rules" below | none |
| 9. Handler | the interface method | `c.Request().Context()` on echo, `c.Request.Context()` on gin, read after the hooks; `*gin.Context` has a nil `Done` |
| 9b. Rights of the reply | asks each restricted member of the reply, each question in a context the client cannot end, with the 5 seconds of a store call | sets that context on the framework's request, then gives the handler's back |
| 10. Response | projection, encoding, headers, one write | app middleware or a hook, which holds the context, may already have written: the boundary then writes nothing and reports it ("Replies and errors") |

The core answers these refusals, never the handler:

- A write that reads its version from a header gets the `preconditionRequired` role (428) when the header is missing or empty, before any issue of its input is reported. `*` in `If-Match` counts as missing. An `If-Match` that is not one entity tag can match no version: that is the `preconditionFailed` role (412). A weak tag is accepted. The handler gets the version without its quotes, as does the request fingerprint, compares it with the stored one, and returns the contract's error for a stale one.
- A restricted member of the body sent without its right gets the denial of `DecideRight<Name>`. When the operation's `forbidden` role has the same code, the core adds the parameters the contract writes for it, such as the member's pointer; they win over the denial's own.
- A restricted member of the reply is asked for once the handler answered, for each object that has it, in the items of a page too, `null` included, with `Purpose.Direction` set to `FieldOutput` and the object's own id as `SubjectID`. A denial, or an object without the text its right is asked of, makes the member absent, never `null`, and is not an error for the client. A caller without a principal loses the member and the hook is not asked, unless the right is open to guests (`guest`). A hook that fails gives a 500: nothing of the reply goes out and the idempotency key is released. A replay asks nothing and an `ETag` is that of the bytes left. The value of the handler is never changed. The hook is asked with the caller as it was before the handler ran; `Value` of a resolved scope is the app's own and cannot be copied.
- A hook asked before the handler runs in the context of the framework's request, which ends with the client. A hook asked of the reply does not: the handler has succeeded, and a question stopped by a disconnect would release the idempotency key, so a retry would write twice. What a hook leaves in the context reaches the next question, and the middleware around the operation finds the context of the handler again.
- A success whose body holds a restricted member, at any depth, never answers 304 from a tag of its version, the one `If-Match` needs: two callers with other rights hold the same tag for two bodies. It is a 200 with the body, and the tag stays on it. A tag of the bytes keeps its 304, since they are the bytes after the rights.

### Idempotency

The store is an interface of the core, with the three calls of the other runtimes; a claim names its owner and expires.

```go
type IdempotencyStore interface {
	Begin(ctx context.Context, claim IdempotencyClaim) (IdempotencyBegin, error)
	Complete(ctx context.Context, claim ClaimID, reply StoredResponse) error
	Abandon(ctx context.Context, claim ClaimID) error
}
```

- `ClaimID` is the key and a random owner token. `IdempotencyClaim` holds it, with the request fingerprint, the operation and the contract's idempotency lifetime. `IdempotencyBegin` answers started, running, mismatch or the stored reply to replay.
- `Complete` and `Abandon` change only a claim with that token, and `Abandon` may be called twice. `Complete` also stores the reply when the claim has expired and no other owner holds the key.
- All three calls run under `context.WithoutCancel` with a timeout of 5 seconds, so a disconnect neither leaves a claim nor loses a reply. An error from `Begin` abandons the claim by its owner token, since the backend may have recorded it, and a deferred release covers a panic, `http.ErrAbortHandler` included.
- What is kept and what is released is ADR 0012's: a handler's 4xx is kept for replay unless marked `no-store`; a rule refusal, a 5xx and a `no-store` error release the claim. A release for a refusal or an error reply ends before the reply goes out.
- Every store expires its claims, since a kill or a crash runs no release. A running claim is kept for the contract's lifetime unless the store has a shorter expiry, a setting of its own, which must exceed the app's longest handler. When `Complete` fails, the reply is sent, the failure is reported, and a retry answers the in-progress 409 until the claim expires.
- The core ships no store; the guide gives one for tests and one over SQL.
- The idempotency key, the request fingerprint and the throttle bucket key have the same bytes as on the Node targets: the SHA-256 of the text `JSON.stringify` writes, with members sorted in UTF-16 order (array-index names first, in numeric order) and ECMAScript numbers. They are computed from the decoded JSON tree, never from the typed input. The strong ETag is the SHA-256, base64url, of the reply's body bytes, as on the Node targets. Shared vectors prove all four before the first release.

### Routes

- Full mounted paths are registered. `Register` takes the `AddRoute` interface on echo and `Handle` with `BasePath` on gin. The boundary creates no group.
- Middleware for one operation, such as a timeout or a rate limit, is `Options.Middleware`. `Register` asks it once per operation and places what it returns just outside the boundary of that route, inside the app's and the group's middleware, on the `HEAD` of a `GET` too. It takes a generated `OperationID`, with one constant per operation, so a misspelt constant does not compile. The guide also shows two entries with `operations`.
- A prefixed group is accepted when its prefix is the start of `mount`, cut at a segment: `e.Group("/api")` serves a contract mounted on `/api`. The rest of each path is registered under it, so the final routes, `Check`, the wrappers, the OpenAPI document and the clients stay the same. gin gives the prefix through `BasePath`. echo's `Group` does not expose it, so the app states it at `RegisterGroup`, which compares it with the path echo returns. Any other prefix, one with a parameter or known only at run time included, is refused, and the message names the `mount` to set: `mount` stays the only source of the path (ADR 0011). On echo a prefix holding a text that takes two echo routes, its percent-encoded form and its decoded one, such as `a%20b`, is refused by name, since a group has one prefix; a prefix that ends before that text is accepted. `Group.Use` called after `RegisterGroup`, on a group whose prefix is the base path, replaces the api's 404 routes: `Check` refuses that and says to call `Use` first. The guide says that on echo a group with middleware replaces the app's 404 and turns 405 into 404 under its prefix, outside the api's base paths.
- The raw path is an input the adapter gives to the core, since a framework may normalise the URL first. Every adapter reads it with the core's `ReceivedPath`, never with `URL.EscapedPath()`: beside a byte Go would have encoded, such as `|`, that method encodes the decoded path again, and an encoded slash comes out as a separator. gin matches that decoded path too, so the route it chose proves nothing. The boundary matches it against the contract template and decodes each value itself. When that match and the route the framework ran differ, or a parameter is empty or holds a raw `/`, it answers the `notFound` 404 of ADR 0016. Engine flags such as gin's `UseRawPath` therefore change nothing it accepts.
- `HEAD` is registered beside each `GET` and runs it, as ADR 0016 says. On echo the explicit route wins over `AutoHandleHEAD`, which changes nothing on a contract route.
- gin parameters take the contract's names. When two operations differ at a position, the first name serves both. `Register` recovers gin's panic and returns an error with its message, which names the new route and the existing one or its prefix. The app must stop on it, since operations are missing.
- A static `:` is escaped (`\:`) on both. gin rewrites it at the first request, so a route added after that answers 404. `Check` compares paths without the escape, since `Routes()` loses it at that request.

### Replies and errors

The boundary encodes with `encoding/json/v2` and its own options and writes the status, headers and body once: no app serializer, gin build tag or error handler changes the wire. It recovers a panic on its own routes as an unknown error, except `http.ErrAbortHandler`: the core releases the claim and returns an abort outcome, and the adapter decides what the client sees. The echo adapter raises the panic again. On gin, `gin.Recovery` would turn it into an empty 200, so the gin adapter answers the api's internal error while nothing of the reply is written, and raises the panic again once a hook or a middleware has written: a cut connection is then the only honest signal. An adapter whose framework runs handlers in a goroutine of its own must never raise it: nothing recovers it there, and the process exits. Once the client is gone, an error that holds nothing but `context.Canceled` is not reported and the idempotency claim is released; a failure joined to it, a hook that answers twice and an error of the store are reported all the same. A declared error without one of its required parameters, and a reply without a final status, are the api's 500, reported, and release the claim. The context the request came in with tells it, not the current one: a hook that cancels the context it leaves hides no error.

To know that a hook wrote, the echo adapter puts its own recording writer in the context while the steps run, and also reads `Committed` before and after them: `Committed` alone misses a short reply that waits in `Gzip`'s buffer. One case stays unseen: a middleware placed after `Gzip` that writes such a reply and then still calls `next`; the client gets an empty, cut response. The guide says that a middleware which answers must not call `next`.

The gin adapter does the same with a writer of its own type, since gin's `Written` misses a body held by `gin-contrib/gzip` or `gin-contrib/timeout`. A status that a hook sets without writing stays pending on gin, and the reply's status replaces it. What a middleware wrote before the boundary is read once, at entry, from `Written` and `Size`, and not after the request's deadline: `gin-contrib/timeout` then writes both without a lock. Two cases stay unseen, for a middleware that answers and still calls `Next`: a body under `gzip`'s minimum length, and a status alone behind `timeout`. The client then gets both replies mixed, and the guide says, as on echo, that a middleware which answers must not call `Next`.

The echo adapter sets `Content-Length`, and echo's `Gzip` removes it when it compresses. The gin adapter leaves it to `net/http`, since `gin-contrib/gzip` sends a reply whose declared length is under its minimum as plain text labelled `gzip`. So on gin a reply over `net/http`'s buffer, and a `HEAD`, may carry no `Content-Length`, unlike on the other servers. The guides give the order of these middlewares and the timeout to use ("Spike").

The reply to an invalid request stops at 100 issues, or once their pointers hold 64 KiB, and always keeps the first one: a pointer repeats the names the client sent, so one long map key over many wrong values would otherwise make a reply many times the size of the request.

No outgoing check is installed. ADR 0016 needs one because app filters may answer on a contract route; here, once the boundary's handler has started, only a hook can write besides it, which is reported ("The check order"). The targets thus have no `responses` nor `bodyValidation` option. A middleware that rewrites a reply afterwards is not checked, and the guide says so.

Go compiles a literal that omits a required field. So the generated encoder refuses, as an unexpected error, an enum value the contract does not list and a nil union that is required. For a type that leads back to itself, it also stops past the 10,000 levels `encoding/json` writes, so a value that holds itself is a 500 too, not a stack overflow that ends the process. A forgotten string, number or date-time still leaves as its zero value: the guide says so and names the `exhaustruct` linter.

The wrappers give the framework's own 404 and 405 the api's format, as the `notFound` 404 of ADR 0016, on paths under the api's base paths only. The contract has no 405. A base path that another api of the app also claims is left to `next`. The wrappers are opt-in: without them the framework's body answers. On gin, a 405 exists only when the app sets `HandleMethodNotAllowed`.

On echo a catch-all of the app, such as `e.GET("/*", page)`, would answer a contract path with its page. So `Register` also adds two routes per base path, `/v1` and `/v1/*`, since the second does not cover the first, with the method `echo.RouteNotFound` and the name `seampact.<api>.notFound`. They go through the given group, so its middleware runs on them. Such a route hides the router's 405 and its answer to `OPTIONS`, so its handler gives them back: on a path that matches a template of an api checked on the engine, a method the contract does not serve gets the 405 with its `Allow`, and `OPTIONS` the 204 with `Allow`, as echo does. Any other path gets the 404, and so does another method on a path of `frameworkRoutes`. Two apis that share a base path may replace each other's routes, without effect.

By default `Check` does not report a catch-all or a parameter that stands in place of a base path, such as `GET /*`, since the api's 404 routes win over it. An operation on the base path itself is the exception: for another method echo goes on past the 404 route, so `GET /*` would answer `GET /v1` beside `POST /v1`, and `Check` asks to list it in `frameworkRoutes` or to remove it.

The echo wrapper acts on a 404 or a 405 only when the router raised it, where `c.RouteInfo().Path` is empty, or when one of these routes did, known by its method and its `seampact.` name together, since an operation may be called `notFound`. The contract's 404 then replaces that 405 too, and the `OPTIONS` answer stays. An app route's own 404 goes to `next`. An api whose base path is `/` cannot stand beside a catch-all: `Check` refuses it as any app route under a base path. `middleware.Static` with `HTML5: true` still turns the 404 into the app's page, and the echo guide gives it a `Skipper` for the base path.

Each adapter module keeps one process-wide registry of the apis checked on an engine, keyed by the engine given to `Check`, as ADR 0016 keys its base paths by app. Its keys are weak pointers, and `runtime.AddCleanup` removes an entry, so an engine a test drops is freed. The wrappers read it at request time. A route another seampact api registered is never an app route: echo tells it by the `seampact.` prefix of `RouteInfo.Name`, gin by the code pointer of the adapter's handler in `RouteInfo`, the same for every api since the handler is one method value and not a closure.

echo's wrapper also renders a 401, 403 or 429 that app middleware returned as an error on a path that matches a contract template, in the api's format, as Hono does ([ADR 0012](0012-access-hooks.md) "Native security layers"). On gin the middleware writes its own body, so no wrapper can: the guide says so, and moves such a check into a hook.

### Body

- The boundary reads the request body itself, under ADR 0016's limits on both the encoded and the decoded bytes. `gzip` and `deflate` are decoded; any other encoding answers 415, `br` included, unlike on the Node targets, since the standard library has no decoder for it. A corrupt stream is a malformed body, and so is a read that fails because the client left, which is not reported.
- A read error that says the body is too large, `*http.MaxBytesError` or an error whose framework status is 413, is the contract's 413: an app's body limit placed before the boundary keeps the contract's answer. A limit that refuses the declared length first, as echo's `BodyLimit` does, answers the framework's own 413. On gin, `gin-contrib/size` writes its own 413 while the body is read: the client gets that one and the boundary reports it, so the gin guide names `http.MaxBytesReader`.
- The JSON is decoded once, in strict mode, then checked, then converted. Bytes after the value are malformed, and so is a lone surrogate escape (`"\ud800"`), which `encoding/json/v2` refuses; the Node, PHP and Python servers answer the same 400, and Spring alone accepts it, since Jackson does. The contract's openness decides on unknown members, never a decoder default.
- The checks name the rules the Node servers name, but for three, on which the Rust targets answer as Go does. A required enum member left out breaks `required`; Node says `enum`, zod's own wording. An integer past 2^53 - 1 that is no multiple of its step breaks `maximum` or `minimum` alone; Node adds `multipleOf`. A text where a list with `minItems` goes breaks `type` alone; Node adds `minLength` when the text has fewer characters.
- The generated reading functions check and convert in one walk over the decoded value, each at a `seampact.Cursor`. An operation's input has a method `read`, and a schema of a request a function `read<Schema>`; `vet<Schema>` does the same for a principal a hook answers, and `check` is for replies.
- A `read` function of a union variant, or of a body sent with a proof, takes `beside`, the names of the members read outside it: the union's tag, the proof's member. They do not count as unknown.
- A proof member sent in the body is reported before the body's own unknown members, as on Node: `Cursor.HoldUnknown` holds these back until the proof is checked.
- An app decompression middleware leaves `Content-Encoding` on echo: a body declared `gzip` without the gzip header is the malformed-body 400, before any hook, and the log names the decompression middleware. On gin, the decompression of `gin-contrib/gzip` removes the header and nothing can be detected: the decoded limit still holds, and a signature is checked over the same decoded bytes. The guide keeps such middleware off contract routes.

### App input rules

Step 8b is ADR 0028's, with one difference. Its section 2 has rules written "in the configured library only". Go has no configured library, since the contract checks are generated; rules are typed functions instead:

```go
type CreateTaskInputRules struct {
	Path    func(ctx context.Context, path CreateTaskPath) ([]seampact.Violation, error)
	Headers func(ctx context.Context, headers CreateTaskHeaders) ([]seampact.Violation, error)
	Body    func(ctx context.Context, body schemas.CreateTask) ([]seampact.Violation, error)
}

type InputRules struct {
	CreateTask CreateTaskInputRules
}
```

- `Violation{Rule, Pointer}` renders as `app.<rule>`. An error or a panic is a 500.
- The rule gets a copy made by generated clone functions, so it can only refuse. A body proof field is not in the type it receives.
- An unknown operation, a part without input and a duplicate do not compile, and a relay operation has no field: ADR 0028's boot refusals become compile errors.
- An app that keeps validator inside its function ends it with `return seampactvalidator.Violations(body, validate.StructCtx(ctx, body))`. The generated types carry no `validate` tag: the app registers its rules on them, with `RegisterStructValidationMapRules` or `RegisterStructValidation`.
- `Violations` takes the validated value because validator's namespace alone does not give a pointer: a map key may hold `.`, `[` or `]`. It follows the namespace along the value and reads the wire names in the `json` tags, so the app registers no tag name function. A place without a wire name points at the nearest parent (ADR 0028). Another struct than the validated one is an error that names the fix, and any error that is not validator's comes back as it is, a joined one included.
- It stops at the 100 issues a reply renders (ADR 0016), since a client chooses how many keys a map has. The issues of one map come in no fixed order, as validator reads it, so which ones are kept varies too.
- For these pointers, the fields of the generated path, query and header types carry a `json` tag with the wire name, a header's in lower case. `seampact.Optional` has a `ValidatorValue` method, which validator reads as a pointer, nil when absent or null; the core does not import validator for it.
- The rule's name is validator's tag. One of alternatives, such as `hexcolor|rgb`, is no usable name and answers `app.invalid` (ADR 0028) until the app gives it an alias. A pointer that is no JSON Pointer (RFC 6901) is logged once per rule, and the issue goes out without it. The guide says so, and that validator ignores a rule registered on a misspelt field and refuses a nil pointer without `omitnil`.

### The boot check

`New`, `Register` and `Check` each return one error listing every problem with its fix. Until `Check` has passed, every contract request answers the api's 500, before its body is read, and logs the missing call, as on Hono (ADR 0020).

| Call | Refuses |
|---|---|
| `New` | another runtime version (ADR 0025 "Version guards"), checked first on the core and the adapter; nil handlers or hooks; a missing idempotency store |
| `Register` | a group whose prefix does not start `mount`; a second call; a route the framework refuses |
| `Check`, both | an app route under a base path that `frameworkRoutes` does not list; another seampact api's route is none, nor, on echo, is a `RouteNotFound` route, such as the two every `Group.Use` adds. `artefacts.bootCheck.frameworkRoutes` as `strict` reads every app route, and off reads none |
| `Check`, both | a contract route that is not on this engine, naming `Register`: it ran on another engine, or its error was ignored |
| `Check`, echo | any other route in the place of a contract route, one with other parameter names included, since echo keeps the last one added: its `RouteInfo.Name` is not `seampact.<api>.<operationId>`. Refused even with `artefacts.bootCheck.frameworkRoutes` off |
| `Check`, gin | `RedirectTrailingSlash` or `RedirectFixedPath` true, with the line to write, such as `e.RedirectTrailingSlash = false` |

Either setting redirects `/v1/tasks/7/` or `/v1//tasks/7`, and both are the whole engine's, so turning them off also changes the app's own routes. `Options.AcceptPathRedirects` keeps them, knowingly losing the contract's 404. Wrapping the engine in an `http.Handler` was rejected: the app would have to serve our wrapper instead of its engine.

### Runtime modules

Four modules in this repository, under `go/` as `php/` and `python/` are. A published path cannot be changed, so these were tried with temporary tags on GitHub ("Spike").

| Module path | Tag | Imports |
|---|---|---|
| `github.com/jubasse/seampact/go/seampact` | `go/seampact/vX.Y.Z` | the standard library only |
| `github.com/jubasse/seampact/go/seampactecho` | `go/seampactecho/vX.Y.Z` | the core, echo v5 |
| `github.com/jubasse/seampact/go/seampactgin` | `go/seampactgin/vX.Y.Z` | the core, gin, and `x/net` v0.64.0, `x/crypto` v0.60.0, `x/text` v0.44.0 and `quic-go` v0.59.1 at least, since `govulncheck` finds reachable advisories in gin v1.12.0's own minimums |
| `github.com/jubasse/seampact/go/seampactvalidator` | `go/seampactvalidator/vX.Y.Z` | the core, validator v10 |

- One module per framework, so no app downloads the other framework. The core is not named `runtime`, which would shadow the standard package.
- An adapter serves one major of its framework, since its public types are that major's. The next major gets a module and a target id of its own, such as `seampactecho6` and `echo6`, beside the first; `seampactecho` stays on echo v5 for good. The same holds for `seampactvalidator` and validator v10.
- The core takes its own request and reply types, and the context as a function, never a framework's type or `http.ResponseWriter`, so an adapter for another router needs no change to it, and one whose framework writes the reply itself hands back the core's reply value.
- Generated code imports the core and its adapter. `seampactvalidator` is an optional helper it never imports.
- All four carry the seampact version, in lockstep (ADR 0025 "Version guards"). The paths have no suffix in majors 0 and 1; from major 2, Go wants each to end with its major, such as `/v2`.
- The generate-time check of ADR 0025 reads the version from the `go.mod` that covers the output directory, or the `Version` constant of a `replace` or `go.work` directory. The fix of `runtime.missing` is the `go get` line. The import path of the output directory is read from the same `go.mod`, and no `go` command is run.
- Go has no launcher: the app downloads the binary, as ADR 0031 "Launchers" says.

### Names and format

ADR 0007 gains a Go column, additive as its section 5 allows:

- Types, operations and members are Pascal case; an enum constant is its type then its value (`TaskStateOpen`). Initialisms keep one case (`TaskID`, `APIForbiddenError`), from a list frozen with the vectors: a later addition would rename generated code.
- A leading digit takes `X` (`X404GoneError`), not `_`: a name starting with `_` is not exported.
- `Error`, `String`, `GoString`, `LogValue` and `ContractError` are escaped as members (`Error_`), since a field and a method cannot share a name. So are `Format` and `MarshalJSONTo`, which generated types also carry, `UnmarshalJSONFrom`, which none carries yet (the checks read a union), and the methods whose signature `go vet` checks, such as `ReadByte`.
- Two identifiers of one Go package, struct or interface that are equal after casing, initialisms and the `X` prefix are refused by `generate` (`name.collision`), naming both.

The printer emits gofmt's output and only the imports a file uses. CI runs `gofmt -l`, `go vet` and golangci-lint on the goldens with `linters.exclusions.generated: disable`, since golangci-lint skips generated files by default.

### Options and their defaults

| Where | Option | Default |
|---|---|---|
| target | `package` | the api's name |
| target | `suffixes`, `escape` (ADR 0007) | ADR 0007's |
| entry | `mount`, `operations`, `frameworkRoutes`, `artefacts.bootCheck.frameworkRoutes` | ADR 0011's |
| `Options` | `IdempotencyStore` | none, required when used |
| `Options` | `InputRules` | none |
| `Options` | `Middleware` | none |
| `Options` | `OnUnexpectedError` | logs through `slog` |
| `Options`, gin | `AcceptPathRedirects` | false |

### Refused by name

`generate` refuses everything ADR 0016 "Refused by name or waiting" lists that applies outside NestJS, and:

| Target | What | Code | Fix |
|---|---|---|---|
| gin | a segment mixing a parameter and text (`{id}:cancel`), on which gin panics | `path.segment.mixed.unsupported` | `/{id}/cancel` |
| echo | a mixed segment other than `{param}:text`, the one shape probed | `path.segment.mixed.unsupported` | a segment of its own |
| both | a literal `*`, which neither router can escape | `path.segment.literal.unsupported` | rename the segment |
| both | a package name that is a Go keyword, `main`, `_` or no Go identifier (a leading digit, a `-`) | `package.name.unsupported` | the option `package` |
| both | an output path below `go.mod` that `./...` skips | `out.package.unsupported` | `outDir: internal/generated` |
| both | two identifiers equal in one package, struct or interface ("Names and format") | `name.collision` | rename one |
| both | a member or a union tag whose wire name holds a comma, a quote, a backtick or a backslash, or is `-`: `encoding/json/v2` cannot read it in a tag | `member.name.unsupported` | rename the member |
| both | a query parameter whose wire style is not `form`, such as an object under `conventions.query.objects: deepObject` | `query.wire.unsupported` | declare its members as parameters of their own |
| both | an object that leads back to itself through required members alone: no JSON satisfies it | `schema.recursion.endless` | make one optional, nullable or a list |
| both | a pattern past a limit of `regexp`, which would panic at the app's start: more than 1000 repetitions, those within each other multiplied (`(?:a{32}){32}`), more than 250 groups within each other, or a program of more than 128 MiB | `scalar.pattern.unsupported` | repeat less |
| both | an identity whose principal has `variants`, until a later release writes the interface | `principal.variants.unsupported` | leave the operations that use it out of `operations` |
| both | a member an operation never sends, until a contract needs it | `fieldRight.always.unsupported` | leave the member out of the operation's schema |
| both | a right on a member of a reply asked of an id that is no text, until a contract needs it | `fieldRight.subject.type.unsupported` | make the id a string |
| both | an `ETag` written from a member that asks a right, until a contract needs it | `fieldRight.entityTag.unsupported` | write the version in a member every caller sees |
| both | a right on a member of a reply that another variant of a union sends without the restriction: the boundary finds the member by its pointer, so it would hide that one too | `fieldRight.union.unsupported` | restrict it with the same right in both variants, rename one of the two members, or remove the operation from `operations` |
| both | a right on a member of each item of a list or a map of the request, until a later release | `fieldRight.pointer.items.unsupported` | ask it of the list itself, or remove the operation from `operations` |
| both | `catchAll`: the wrappers take its place | `options.catchAll.unsupported` | install or leave out the wrapper |
| both | `artefacts.bootCheck.hooks` other than `error`: the compiler already refuses a missing hook | `artefacts.bootCheck.hooks.unsupported` | remove the key |
| both | `hooks: vendored` | `options.hooks.unsupported` | the published core |
| both | `artefacts.nativeDocs`, not declared: neither framework has a document to complete | `config.artefacts.unknown` | seampact's OpenAPI document |

On gin, dispatching several mixed segments from one route was rejected: gin's route list and per-route middleware would no longer match the contract. The first consumer that needs it reopens this. echo v4 is no target: its bug fixes end on 2026-12-31 and its API differs.

### Compatibility floors

| Dependency | Floor | Source |
|---|---|---|
| Go | 1.27 | stable `encoding/json/v2` ([release notes](https://go.dev/doc/go1.27)); raised only when a generated file needs it |
| echo | v5.4.7 | security fixes up to v5.4.7 ([changelog](https://github.com/labstack/echo/blob/v5.5.0/CHANGELOG.md)) |
| gin | v1.12.0 | the current release; its advisories are fixed by v1.9.1 ([index](https://vuln.go.dev/index/modules.json)) |
| validator, optional | v10.30.6 | the version probed |

CI runs each framework at its floor and at its latest release, on the newest 1.27 patch, as the sample apps do. A module cannot require a patched Go without forcing the app's toolchain, so the guide names Go 1.27.5, the lowest patch that `govulncheck` leaves clean ("Spike"). An adapter module requires its framework's floor, not its latest version: Go takes the highest version any module asks for, so an app could otherwise not stay on the floor.

### The consumer and the proof

One sample app per framework, `scripts/consumers/targets/echo` and `gin`, serves the reference contract. `seampact test server` runs the `default`, `hand-written` and `boot` profiles on it (ADR 0015), built with `-race`. A missing hook or handler is a compile failure here, so those boot variants are proven by `go build` failing with the method's name. A test logs a secret held by each kind of type in ADR 0023's "Redaction" and finds it neither in `%+v` nor in either slog handler's output. The two apps share their handler sources but for the import path: generated types are distinct per entry.

## Delivery

Each lane is one PR and ends green.

| Lane | Delivers | Proof |
|---|---|---|
| go-1 | the compile check: a hand-written boundary for `createTask`, `getTask` and `payments` on both frameworks, covering the points of "Spike" | tests at the floor and the latest versions |
| go-2 | `go/seampact`: decoding, path match, steps 1 to 10, idempotency, versions | unit tests; the shared vectors |
| go-3 | the Go column of ADR 0007, the Go printer, the shared generator family: types, checks, errors, rules | naming vectors; goldens under `gofmt`, `go vet`, golangci-lint |
| echo-1 | `go/seampactecho`, the `echo` generator, the generate-time runtime check | golden compiled |
| echo-2 | the sample app, its workflow, the compatibility row, `docs/backend/echo.md` | the suite, `input-rules` included |
| gin-1 | `go/seampactgin`, the `gin` generator, its compatibility row | golden compiled; `govulncheck` |
| gin-2 | the sample app, its workflow, `docs/backend/gin.md` | the suite, `input-rules` included |
| go-4 | `go/seampactvalidator`; the release step that tags the core, then the modules that require it | unit tests; an install from the published tags |
| go-5 | paged lists: the page reply of `go/seampact`, the page structs and page contracts of the generator, and the restricted members of the items | unit tests; generated packages called through `seampact.Serve` |

## What rests on reading alone

go-1 checked the points this section listed ("Spike"), but for the module paths on the public proxy and checksum database, whose entries are permanent: the first pre-release proves them. Decided here and not run yet, each with a test in its lane:

| Lane | Point |
|---|---|
| go-2 | the api's 500 before `Check`, given before the body is read; the cap of 100 issues; `app.invalid` for an alternative tag; `no-store` errors; the ETag; the version guard; the problem's exact members |
| go-3 | the encoder's refusal of an unlisted enum value and of a nil required union |
| gin-1 | `AcceptPathRedirects` |
| echo-2, gin-2 | a request id, a proxy, a client disconnect and a graceful stop; on gin, CORS |

## Spike

What was probed or served, with its results, and the framework facts kept for the guides: [0032-go-targets/01-spike.md](0032-go-targets/01-spike.md).

## Consequences

- A handler moves from echo to gin by changing an import path; hooks change their context type.
- Most of the boot check becomes the compiler's work; what remains needs one `Check` call.
- An app on Go 1.26 cannot use the targets.
- An app without the wrappers answers unknown paths under a base path in the framework's format.
- A CORS preflight stays with the app's middleware.
- Laravel Rust and Laravel Go are adapters of their own, each on its language's runtime. The core here serves Laravel Go without a change ("Spike"); the rest of its design is not in this ADR.
- ADR 0007 gains its Go column, ADR 0012's target table two rows, and ADR 0028 the family without a library, in the lanes that deliver them.

## Traceability

- FRs: FR-5 (the check order), FR-14 (cases refused by name), FR-16 (server boundaries), FR-25 (framework routes and the boot check), FR-35 (the shared suite); amendments A30, A36, A40, A41, A47.
- ADRs: 0007 (names), 0011 (app config, `mount`), 0012 (placement and obligations), 0015 (header, suite profiles), 0016 and 0020 (the shared rules), 0025 (runtime packaging), 0028 (app input rules), 0031 (the binary).
- Proof in the development phase: the review of this ADR, go-1's compile check, and the end-to-end gate on the two consumers.
