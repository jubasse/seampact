# ADR 0033: The axum and actix-web server targets

Status: accepted

## Context

The [roadmap](../roadmap.md) puts Rust servers after 2.0.0: axum, then actix-web. This ADR fixes both targets: the code generated into a Rust app, and the crates that code calls. The generator's own Rust is [ADR 0031](0031-rust-core.md).

[ADR 0012](0012-access-hooks.md) fixes what every server target does around the developer's handlers, [ADR 0020](0020-hono-target.md) the raw-path match, and [ADR 0028](0028-app-input-rules.md) the app's own input rules. What this ADR does not restate holds as they say.

Framework behaviours that shape the placement (axum 0.8.9 on matchit 0.8.4, actix-web 4.24.2; "Sources and spike" says how each was seen):

| Point | axum | actix-web |
|---|---|---|
| Threads | a handler future is `Send`, shared state is `Send + Sync` | one single-threaded runtime per worker: nothing has to be `Send` |
| Route choice | static segments first, whatever the order; two equal routes panic | registration order, silently: the first match wins |
| Path match | on the raw path; a parameter in the middle of a path matches an empty segment | on a path already decoded, except `%2F`, `%25` and `%2B` |
| Invalid UTF-8 in a path | `RawPathParams` refuses it | replaced by U+FFFD, silently |
| `HEAD` on a `GET` route | runs the `GET` handler | 405 |
| A method the path does not serve | 405 with `Allow` | an empty 405 |
| A client that disconnects | the handler future is dropped | the handler completes (HTTP/1.1) |

## Options

- Output: a module of the app, or a crate of its own. Choice: a module. A crate would make seampact write a `Cargo.toml` and a workspace member into the app, and Rust's orphan rule would then stop the app from implementing a library's trait on a generated type.
- Shared runtime: one async pipeline for both frameworks, or synchronous steps that each adapter calls. Choice: synchronous steps. The pipeline compiled for both, but took more code: 50 lines, plus about 53 per adapter.
- Runtime types: the `http` crate's, or neutral ones. Choice: neutral, since axum is on `http` 1.x and actix-web on 0.2.
- Contract validation: a library, or generated code. Choice: generated code over `serde_json::Value`. serde stops at the first error, and `validator` runs on structs that are already built, so neither reports every issue at once.
- Hooks: extractors and middleware, or traits called by the boundary. Choice: traits. An extractor or a middleware runs before the body is read, which puts step 2 before step 1.
- Trait bounds on actix-web: axum's `Send + Sync`, or none. Choice: none. Axum's bounds would refuse the per-worker state actix-web apps use, and an implementation that meets them still works.
- axum version: 0.8, or the next breaking release. Choice: 0.8, since the next one has no date. Code that names axum stays in `router.rs` and `seampact-axum`. `seampact-axum` stays on axum 0.8 for all of 2.x; the next breaking axum release gets its own crate.
- Contract types: generated structs, or an app type mapped to each schema. Choice: generated structs, with `From` in the app. A mistake in a mapped type's names or serde rules shows up as a wrong reply.

## Decisions

### Crates

Three crates on crates.io, at the generators' version ([ADR 0025](0025-runtime-packaging.md)):

| Crate | Holds | Imports |
|---|---|---|
| `seampact-runtime` | neutral request and reply types (method, status, headers as bytes); the raw-path match, body decoding, issues, reply and error rendering; the hook result types, the idempotency store trait and its claim guard; the boot check of the versions and the public origin, with `BootError`; the version constant | `serde`, `serde_json`, `flate2`, `getrandom`, `percent-encoding`, `regex`, `sha2`, `tracing`; `validator` behind the feature of that name. No framework, no `http`, no tokio |
| `seampact-axum` | the body read, the conversion of requests and replies, the panic catch, the guard's spawner, `Options` | `seampact-runtime`, `axum` 0.8, `tokio` (`rt`), `futures-util`, `http-body-util` for the limit error of `to_bytes` |
| `seampact-actix-web` | the same for actix-web | `seampact-runtime`, `actix-web` 4.18.2 or later without its default features, `futures-util` |

- The steps in `seampact-runtime` are synchronous, and nothing there asks app code for `Send`. The one exception is the idempotency store: the trait is `Send + Sync` with `Send` futures, which both frameworks accept and real stores satisfy.
- The crates live in a Cargo workspace of their own, `rust/`, beside `jvm/`, `php/` and `python/`. The root workspace's minimum Rust is its pinned toolchain (ADR 0031), which is too high for apps.
- ADR 0025's guards apply to `seampact-runtime` and the adapter crate. `generate` reads both installed versions from the app's `Cargo.lock` (`runtime.missing`, `runtime.version-mismatch`), and the constructor checks both again at start (`runtime.generated-for-other-version`). Each crate's version constant is Cargo's own at compile time (`CARGO_PKG_VERSION`), the exact version the app builds, so the release stamps the manifest only.
- `Options`, `BootError`, `ClaimId`, `IdempotencyClaim`, `IdempotencyBegin`, `StoredReply` and `Violation` are `#[non_exhaustive]` with constructors, so a minor release can add to them.
- The tables the generated code writes (`RequestContract`, `IdempotencyContract`, the templates and the others) have private fields: a `const` constructor takes what is required and a `const` `with_` method each optional part, so a patch can add the optional field ADR 0025 allows. The enums only generated code or an adapter writes are `#[non_exhaustive]`.
- `seampact-axum` also exports its per-request steps (body read, conversions, panic catch) without an `axum::Router`, for an adapter whose router cannot merge one.
- Rust has no launcher: the app downloads the binary (ADR 0031, "Launchers").

### The generated tree

One directory per api under the entry's `out`:

```text
src/generated/tasks/
  mod.rs        modules and lint header
  schemas.rs    the contract's schemas and enums
  operations.rs operation inputs, contexts, results and errors
  validate.rs   step 6, one function per operation
  contract.rs   the tables the runtime reads: the api, then each operation, its request, identity and idempotency
  handlers.rs   one trait per resource
  hooks.rs      the hook trait
  rules.rs      the input rules trait and the wire-name table
  router.rs     routes, orchestration, constructor (the only file that names the framework)
```

The app declares the module itself: `mod generated { pub mod tasks; }` in `main.rs`. Generated paths are `super::` or `::crate_name::`, never `crate::`, so an app that wants an isolated crate points `out` into a crate it owns. Both layouts come from one output, with no option.

The samples come from `updateTask` of the reference contract (`PATCH /v1/channels/{channelId}/tasks/{taskId}`), shortened, on axum.

`mod.rs`:

```rust
#![allow(clippy::enum_variant_names, clippy::large_enum_variant, clippy::upper_case_acronyms)]
#![allow(clippy::wrong_self_convention)]
#![allow(dead_code, unused_imports)]

mod contract;
pub mod handlers;
pub mod operations;
pub mod schemas;
mod validate;
```

The two rustc lints fired in an app that uses part of the module. Three clippy lints fire on enums whose names and sizes come from the contract, and the fourth on the method of an operation named `fromTemplate`. It is `allow`, not `expect`, since nothing fires in the crate layout. An app that sets one of them to `forbid` needs that layout.

`schemas.rs` and `operations.rs` are never re-exported flat, since a schema and an operation type may share a name (`GetTasksBatchInput`).

`schemas.rs`:

```rust
#[derive(Clone, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
pub struct UpdateTask {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "expectedVersion")]
    pub expected_version: i64,
}
```

`operations.rs`:

```rust
pub struct UpdateTaskInput {
    pub path: UpdateTaskPath,
    pub headers: UpdateTaskHeaders,
    pub body: schemas::UpdateTask,
}

pub enum UpdateTaskResult {
    Status200(UpdateTaskResponse200),
}

pub struct UpdateTaskResponse200 {
    pub body: Task,
}

pub enum UpdateTaskErrors {
    ApiNotFound,
    StateConflict,
    Internal(Box<dyn ::std::error::Error + Send + Sync>),
}
```

`validate.rs`:

```rust
pub(super) fn update_task(request: &DecodedRequest) -> Result<UpdateTaskInput, Issues>;
```

`handlers.rs`:

```rust
pub trait TasksEndpoints: Send + Sync + 'static {
    type ChannelScope: Clone + Send + Sync + 'static;

    fn update_task(
        &self,
        context: UpdateTaskContext<Self::ChannelScope>,
        input: UpdateTaskInput,
    ) -> impl Future<Output = Result<UpdateTaskResult, UpdateTaskErrors>> + Send;
}
```

`hooks.rs`:

```rust
pub trait TasksHooks: Send + Sync + 'static {
    type ChannelScope: Clone + Send + Sync + 'static;

    fn authenticate_user(
        &self,
        request: AuthenticateUser<'_>,
    ) -> impl Future<Output = Authentication<schemas::UserPrincipal, UserDenial>> + Send;
}
```

`rules.rs`:

```rust
pub trait TasksInputRules: Send + Sync + 'static {
    fn update_task(
        &self,
        input: &operations::UpdateTaskInput,
    ) -> impl ::std::future::Future<Output = InputRuleResult> + Send {
        let _ = input;

        async { Ok(Vec::new()) }
    }
}

pub type InputRuleResult = Result<Vec<Violation>, Box<dyn ::std::error::Error + Send + Sync>>;

pub static UPDATE_TASK_NAMES: InputNames = InputNames::new(&[
    (RequestPart::Path, WireShape::Object(&UPDATE_TASK_PATH_FIELDS)),
    (RequestPart::Body, WireShape::Object(&UPDATE_TASK_SCHEMA)),
]);
```

`router.rs`, the part the app calls:

```rust
pub fn router<S, A, H, R, I>(
    api: A,
    hooks: H,
    rules: R,
    store: Arc<I>,
    options: Options,
) -> Result<Router<S>, BootError>
```

An operation without a resource is in the trait of its surface (`AppEndpoints`), as on the other servers.

On actix-web the traits drop `Send`, `Sync` and `+ Send`, while the boxed errors keep theirs; `schemas.rs`, `operations.rs` and `validate.rs` are the same text. The app writes `async fn` in its `impl` on both.

### Names and types

- Rust names follow [ADR 0007](0007-cross-language-naming.md): Pascal types, snake case operations and members, Pascal enum members, and a trailing `_` on a reserved word (`type_`) with a serde rename. Rejected: raw identifiers, which `crate`, `self`, `super` and `Self` do not have. Rust becomes a language of that ADR: a naming list and a column in the vectors. The list, frozen with the vectors, also holds the prelude's type names, since a schema `Option`, `Result` or `String` would shadow what the generated files use, and `Internal` for error variants.
- Two items of one module, struct or trait that are equal after casing and the trailing `_` are refused by `generate` (`name.collision`), naming both.
- A member both optional and nullable is a three-state `Field<T>` of the runtime, since plain serde reads an absent member and `null` the same.
- The contract's docs are the doc comments of the types, their members and the variants of a union, kept as Markdown. Brackets and angle brackets are escaped, so nothing links to an item or is read as HTML, and every code block is marked `text`, or `cargo test` would compile it. A schema or member the contract deprecates ends with the line "Deprecated.", without the attribute, which would warn inside the generated code.
- An operation's input holds the parts of the request its handler reads. The headers the boundary consumes (credentials, CSRF token) and the proof fields of a body are checked and are in no struct. The body of a signed request is printed as `[redacted]`.
- Dates, UUIDs and decimals are strings the boundary has already checked. Rejected for now: `time` or `chrono`, since choosing one would impose it.
- A type that holds a sensitive value gets a written `Debug` that prints `[redacted]`, the list being ADR 0023's [Redaction](0023-laravel-target/09-redaction.md). Serializing it still shows the value.
- Every operation returns its generated `UpdateTaskResult`, an enum with one variant per success status, even with a single one. Each variant holds a struct with the body and the declared response headers; those the boundary writes itself, such as `Idempotency-Replayed`, are not among them. It writes the `ETag` of an item versioned by `If-Match` from the item's version, a version no entity tag can hold being the 500, and the `Deprecation`, `Sunset` and successor `Link` of a deprecated operation; an error carries none of them, and a replayed reply those of the first. `From<Task>` is generated when the only success is a body without headers, so a handler writes `Ok(task.into())`. An undeclared status or code cannot be written. The error enums implement `Error` by hand, so the app needs no `thiserror`. On a route with `cache`, a success carries the `Cache-Control` and `Vary` of its caller, and with `etag` an `If-None-Match` of its tag is answered 304; an item versioned by `If-Match` whose body holds a restricted member never answers 304, since its version says nothing of what the caller may see. A 304 carries that `Cache-Control`, `Vary` and `ETag`, the headers of a page and, of what the handler answers, only `Vary`, `Content-Location` and `Expires`, which a cache updates from it (RFC 9110, 15.4.5).
- The app implements `From<AppError> for UpdateTaskErrors` to use `?`. `Internal` answers the api's 500 and calls the `on_unexpected_error` hook. `actix_web::Error` is not `Send`, so an actix-web app maps it first.
- The principal is the generated struct of the contract (`UserPrincipal`): the boundary validates it and reads its members for scopes and the idempotency key (ADR 0012). `validate.rs` holds the readers of what it reaches; a principal that breaks its schema is the api's 500, reported with the pointers of the issues and never a value, and one that keeps it is serialized once. The value of a resolved scope is an associated type, so the app's own, bound by `Clone + Send + Sync + 'static` whatever the contract, as axum asks of its state: a right on a member of a reply is asked after the handler took its copy. An app puts a heavy value in an `Arc`, and the router copies a value only on an operation with such a right. Record loaders wait, as on the other servers and for the reason ADR 0032 gives: a later release adds them through an entry key that names the resource types. Until then the output hook of a restricted member receives the id of the object that holds it, not the object itself.

`TasksHooks` has one method per identity, right (`decide_right_<name>`), rule (`decide_rule_<name>`) and scope the api uses, so a right and a rule of one name do not clash. The three hook results (authenticate, decide, resolve scope) also have an `Internal` variant for an unexpected failure, never read as allow. `on_unexpected_error` is its only method with a default body. It logs through `tracing`, by way of the runtime, and so do the boundary's own messages.

An identity without `errors` always has the api's error of the role `unauthenticated` in its denial enum, asked by an operation or not, so an operation added later renames nothing; on a route with `onRefused: anonymous` the router reads any `Denied` as a guest.

Each hook takes one request struct, generated beside the trait (`AuthenticateUser`). The framework's view of the request in it is the `HookRequest` type of the adapter's crate, whose path the generator receives.

The idempotency store is an argument of `router(..)` and `TasksRoutes::new(..)`, an `Arc<S>` the app builds once in `main`, never a member of the hooks. The argument exists only when an operation needs it.

### Placement on axum

```rust
let store = Arc::new(AppStore::new(pool.clone()));
let tasks = generated::tasks::router::router(TasksApp::new(pool), AppHooks, NoRules, store, Options::default())?;
let app = Router::new().merge(tasks).layer(TraceLayer::new_for_http());
```

- The generated router holds its own state, so it merges into an app router of any state type. The app owns `main`, the listener and the layers.
- Routes are grouped by path shape, not by path text, and registered with positional names (`{p1}`), as on Hono. The boundary reads the values from the raw path, so the names are internal. Two contract paths that differ only in parameter names would otherwise panic axum at start.
- One `route` per path shape, with the methods it serves and a method fallback that answers the path's `notFound` 404. axum adds `Allow` to that reply. An app route with the same path and method panics at start, and so does one of the same shape under other parameter names. Two generated routers that serve different methods of one path shape, from two entries or two apis, panic at `Router::merge` too ("Cannot merge two `MethodRouter`s that both have a fallback"): keep one entry per path.
- `merge`, never `nest`. Under a nest the generated route finds axum's `NestedPath` and answers the api's 500, with the fix in the log: write the prefix in the entry's `mount`.
- The base-path 404 is a function the app calls from its own fallback, `not_served(&Uri) -> Option<Response>`. Rejected: a generated fallback, since merging two routers that both have one panics; a generated `/v1/{*rest}` route, since matchit refuses it beside any route with a parameter at that position. Without the call, an unknown path gets the app's 404.

### Placement on actix-web

```rust
let store = Arc::new(AppStore::new());
let routes = generated::tasks::router::TasksRoutes::new(api, hooks, NoRules, store, Options::default())?;
HttpServer::new(move || App::new().configure(routes.configure()))
```

- The generated code registers one `web::resource` per path shape, with positional names as on axum: two resources for one shape would leave the second dead, silently. It never registers a `web::scope`: a scope takes every path under its prefix, so a second scope on one prefix is dead.
- Registration order is the priority, so the generator sorts its routes segment by segment: literal, then parameter.
- Each resource has a default service that answers the path's `notFound` 404 for a method the contract does not serve. A contract path therefore belongs to the generated code: an app method on it is never reached. Rejected: method guards alone, which leave actix-web's empty 405.
- A `GET` route is registered for `HEAD` too.
- The base-path 404 is a last resource, registered on the base path and on `{rest}*`, since `{rest}*` alone does not match the base path. An app route under a base path is served only when the app registers it before `configure`, as on Hono (ADR 0020). `generate` refuses two actix-web entries whose base paths are equal or nested while both keep `catchAll: true` (`path.base.shared.unsupported`); the entry that keeps it is configured last, or its 404 hides the other's routes. The generated code never sets the app's default service.
- An app route registered first shadows a contract route, with no error. The router exports `OPERATIONS`, the method and path of every route, and the guide shows a test that calls each one.
- The mount check compares `match_pattern()` with the expected pattern, and answers the api's 500 with the fix in the log.
- State is moved into the route closures. Rejected: the `web::Data` extractor, whose missing data is a 500 at run time.

**Not compiled yet.** `TasksRoutes::new(..) -> Result` with per-worker state that is neither `Send` nor `Sync` was reasoned, not built. `HttpServer::new` takes a `Send` factory, so such a value cannot be moved into it; the app builds it inside the factory, where an error cannot propagate. This is the first thing actix-1 proves. The form to try: call `new` once in `main` for its error, drop the value, then call it again in the factory, each time with a clone of the one store built in `main`.

### The check order

The order is ADR 0012's ([The check order](0012-access-hooks/05-the-check-order.md)). "Runtime" is a synchronous step of `seampact-runtime`; "adapter" is async code of the framework's crate or of `router.rs`.

| Step | Who | What the framework changes |
|---|---|---|
| 1. unknown route, 404 | runtime, on the raw path | axum: a parameter in the middle of a path matches an empty segment, so `/channels//tasks` reaches `/channels/{channelId}/tasks`, and the route answers the base-path 404; `/tasks/` reaches no route and needs `not_served`. actix-web: `%73earch` reaches the `search` route; the raw match differs, so the route answers the path's 404 |
| 1. path decoding | runtime, strict | The raw path is decoded on both. actix-web's own decoding would accept `%FF` |
| 1. 413, 415 | adapter reads, runtime decides | A declared length over the limit is refused before reading. The read is bounded: axum `to_bytes`, actix-web `Payload::to_bytes_limited`. The runtime decodes `gzip` and `deflate` and counts both sizes; any other coding is 415. The app's own limits do not apply. actix-web's `Decompress` is not used: it lets an unknown coding through |
| 1. malformed body, 400 | runtime | None: no `Json` extractor runs |
| 2. authenticate | adapter awaits the hook | The hook's request view comes from the adapter crate and reads the extensions the app's own layers set. axum: `Body` is not `Sync`, so the request is split into parts and body before the first `.await` |
| 3 to 5. requirements, scopes | runtime decides, adapter awaits the hooks | actix-web: the hook's view never hands out the `extensions()` borrow, since a later `extensions_mut()` would panic |
| 6. version header | runtime, before the input is validated | None. A missing or empty header, or `If-Match: *`, is the operation's `preconditionRequired` code (428); an `If-Match` that is not one entity tag is its `preconditionFailed` code (412). The version replaces the tag, a weak one too, before the idempotency claim digests the headers; the handler gets it unquoted and returns its own error on a stale one |
| 6. input | runtime, on `validate.rs` | None. A failed conversion after a clean validation is a 500 |
| 7. restricted fields | adapter awaits the hook, runtime answers | None. A member of the body sent without its right is the denial's code (403), with the member's pointer in its parameters |
| idempotency claim | runtime guard, adapter awaits | "Idempotency" |
| 8b. app input rules | adapter awaits the rule | "App input rules" |
| 9. handler | adapter awaits, a panic caught | A panic is the api's 500 on both, with `catch_unwind`. No effect under `panic = "abort"` |
| 10. restricted fields of the reply | adapter awaits the hook, runtime removes | None. The right is asked for each object of the handler's body that has the member. A denial, or an object without the id the right is asked of, makes the member absent, never `null`, and tells the caller nothing; a hook that fails is the 500 and releases the idempotency claim. The store keeps the reply without the member. The rights of one object are asked in their order, each of what the last one left, so a member whose id another right hid is absent and not asked. A replay sends the stored reply, and asks none of these rights again. The members of such a reply may be in another order than the declared one |
| 10. reply | runtime renders | Typed results leave no undeclared status. A layer or middleware of the app can still change the reply after the boundary; no check sees it |

- In step 1, the raw path is an input the adapter gives to the runtime, never read back from the framework's routed URI, which may have been normalised.
- The async orchestration is generated per operation in `router.rs`: 34 lines on axum and 38 on actix-web for one `PATCH`.
- The value checks of step 6 (types, lengths, patterns, formats, unions) are generated into `validate.rs`; the runtime holds the list of issues they fill.
- Patterns run on the `regex` crate, behind the `Pattern` of `seampact-runtime`, so the app adds no dependency; the generator compiles each one with the same crate and refuses by name one it cannot: [ADR 0003 section 9](0003-schema-language/09-portable-regular-expressions.md) keeps only patterns a linear engine reads.
- The decoder stops at 64 levels, the default of .NET's `System.Text.Json`: the typed readers recurse over the value, and the deepest body of a wide recursive schema must read within 1 MB of a worker's stack.
- The decoder refuses a duplicate member as a malformed body, as the Go targets do; `serde_json::Value` alone keeps the last.
- The decoder follows the PHP and Python servers where Node accepts more. A client sees these differences; "400" is the invalid-request error of step 1:

| Request | Rust | Node |
|---|---|---|
| A path parameter that is not UTF-8 (`%FF`) | 400, on that parameter | the validation reads the text still encoded |
| A body that is not UTF-8 | 400 | the invalid bytes become U+FFFD |
| A lone surrogate escape in a body (`"\ud800"`) | 400, as on Go | a `type` issue of step 6, after authentication |
| A member twice in one object of a body | 400 | the last one counts |
| A body nested deeper than 64 levels | 400 | no limit |
| A number past every double in a body (`1e400`) | 400, before authentication | an issue of step 6, after it |
| `Content-Encoding: br` | 415 | decoded, where the platform has a decoder |
| An integer past 2^53 - 1 that is no multiple of its step | `maximum` or `minimum` alone | that rule, then `multipleOf` |
| A required enum member left out | the rule `required` | `enum`, zod's own wording |
| Several unknown keys in one object | in alphabetical order | in the order sent |
| The keys of a `table` answer | in alphabetical order, from a `BTreeMap` | in the order of the handler |
| The members of an error body, of a page body and of a success inside an envelope of its format | in alphabetical order, from a sorted `serde_json::Map`, unless the app enables `preserve_order` | in the order of the format's or the paging style's template |
| A count or a record number of a page past 2^53, in its body and headers; one past `i64` | exact; left out, with what follows from it | a rounded double |
| The link to a next page number or offset past 2^53 - 1, which the route refuses | no `next` | a link Node rounds, such as to the page itself |
| `Content-Type` of a success whose media ends in `+json` | the contract's media | `application/json` |
| A text where a list with `minItems` goes | the rule `type` | `type`, then `minLength` when the text has fewer characters |

- Two answers follow Node where PHP differs. A path parameter that holds `;`, or decodes to `.` or `..`, is served; PHP answers 404. A body both over the limit and of another media type is a 415; PHP and Python answer 413.
- Rust checks values as the `seampact-consistent` rules of zod do: a Node server on the default native rules also accepts some values the contract refuses, such as a non-multiple that floating-point rounding hides, and refuses a lower-case `t` or `z` in a date-time and a UUID outside the RFC variants.
- `Content-Encoding: x-gzip` is a 415; PHP decodes it.
- A gzip body of more than 1024 members is a 400: each member costs a decoder before authentication, and the other servers have no such limit.
- A reply header that holds a control character other than a tab is the api's 500, before the reply is stored for a replay. Node finds it only when it writes the reply.
- A negative delay writes no `Retry-After`; Node writes the negative number.
- An empty credential counts as absent, whatever carries it, so it does not lift the CSRF check of a cookie sent beside it.
- A declared error without a parameter the contract requires is the api's 500, reported and never kept for a replay.
- A cookie loses the spaces and tabs around it only, as RFC 6265 says; Node also drops a last byte 0xA0.
- A decoded body of small objects takes about 83 times its bytes in memory. No server caps the number of values, so the Rust backend guide gives this factor beside `bodyLimit`.
- The typed values come on top: a list holds one struct for each item, so a list of `{}` on a schema of 42 members takes over 300 times the body, and the guide advises `maxItems` on every list of objects.
- A header is read as Latin-1, and a reply header given as text is written so, as on Node. A text with a character past U+00FF goes out as UTF-8, where Node refuses it.
- `Options` takes a `client_address` function, defaulting to the connection's peer: `ConnectInfo` on axum, present only when the app serves with it, and `peer_addr()` on actix-web. The default reads no forwarded header. A throttle keyed on an absent address refuses the request.

### Idempotency

The store trait has the three calls of the other runtimes, with two additions: a claim names its owner, and a claim expires.

```rust
pub trait IdempotencyStore: Send + Sync + 'static {
    fn begin(&self, claim: &IdempotencyClaim) -> impl Future<Output = Result<IdempotencyBegin, BoxError>> + Send;
    fn complete(&self, claim: &ClaimId, reply: StoredReply) -> impl Future<Output = Result<(), BoxError>> + Send;
    fn abandon(&self, claim: &ClaimId) -> impl Future<Output = Result<(), BoxError>> + Send;
}
```

- `BoxError` is `Box<dyn Error + Send + Sync>`, the crate's one name for an error of the app: a store returns its own errors with `?`.
- `ClaimId` is the key and a random owner token: 128 bits from `getrandom` 0.3, the version `rand` 0.9 already brings into an app. `IdempotencyClaim` holds it, with the request fingerprint, the operation and the contract's idempotency lifetime. `IdempotencyBegin` answers started, running, mismatch or the stored reply to replay.
- `abandon` and `complete` change only a claim with that token, and `abandon` may be called twice. `complete` also stores the reply when the claim has expired and no other owner holds the key.
- A guard holds the claim. It is armed before `begin` is awaited, since a failed `begin` may already have recorded the claim, and disarmed when the handler's reply goes to `complete`. `begin` and `complete` each run in a task of the guard's spawner that the route awaits. A cancelled request still stores its reply, and one cancelled during `begin` releases its claim once the store has answered: released at once, the claim could be recorded after its release and answer 409 until it expires. A `complete` that fails is logged and releases nothing, since the handler has run; the reply goes out. The store is `Arc<S>` and its futures are `Send`, which allows it.
- What is kept and what is released is ADR 0012's: a handler's 4xx is kept for replay unless marked `no-store`; a rule refusal, a 5xx and a `no-store` error release the claim.
- A release for a refusal or an error reply is awaited before the reply goes out: when it was only spawned, an immediate retry got the "in progress" 409.
- A release after a cancellation (a timeout layer, an axum disconnect, a panic) is spawned by the guard's `Drop`. axum uses the current tokio handle; actix-web the system arbiter, since a worker's own runtime is gone at shutdown. The adapter supplies the spawner of this release and of the `begin` and `complete` tasks, since a framework may need its own task context around the store; `seampact-runtime` only takes it as a parameter.
- Once the handler has answered, a cancellation releases nothing; an unexpected failure still releases the key, as any 500 does. On an idempotent route whose reply asks hooks (the rights of restricted members), the hooks, the rendering and the settlement run in a task of the spawner that the request awaits (`settle_in_task`), so a client gone there still has its reply stored and its retry does not run the handler again. The task keeps the request's `tracing` span, not the task-locals of the app; when the runtime drops it, the claim stays until it expires. A right hook that never answers in it is not stopped when the client leaves, and nothing bounds it: the app gives its hooks their own timeout.
- The request table has to declare the key header as one text: the generator refuses a contract that types it otherwise, and `claim` answers an unexpected failure on such a table, since a request taken for one without a key would run every retry again.
- **Every store must expire its claims.** A forced actix-web shutdown, a kill or a crash runs no guard. Expiry is part of the trait's contract. A running claim is kept for the contract's lifetime unless the app sets a shorter expiry, which must exceed its longest handler.
- The idempotency key, the request fingerprint and the throttle bucket key have the same bytes as on the Node targets: the SHA-256 of the text `JSON.stringify` writes, with members sorted in UTF-16 order (array-index names first, in numeric order) and ECMAScript numbers. They are computed from the decoded JSON tree, never from the typed input. The strong ETag is the SHA-256, base64url, of the reply's body bytes, as on the Node targets. Shared vectors prove all four before the first release.

A stored reply whose status is not from 200 to 499 is the api's 500: none is ever recorded, so the store read its record wrong.

Rejected: expiry alone, with no guard. Every timeout would then answer 409 until the claim expires.

The guides state the difference: an axum disconnect cancels the handler and frees the key, so a retry runs a half-done handler again; on actix-web the handler completes and its reply is stored.

### App input rules

ADR 0028 writes a rule in the configured validator library. Rust has none here, since the contract checks are generated, so the rules are the trait of `rules.rs`:

- one method per operation with input, over the whole input as on Spring; the default accepts;
- it returns the violations, each with its part, its pointer and its rule name, rendered `app.<name>` (`app.invalid`, logged once, for a name [ADR 0028](0028-app-input-rules.md) does not accept; a pointer that is no JSON Pointer is logged and left out), or an error: a `Box<dyn Error + Send + Sync>` that is the api's 500 and releases the claim;
- it takes `&Input`, so it can only refuse;
- `NoRules` is the empty implementation;
- a misspelt operation, a missing part and a rule on a relay do not compile, which replaces ADR 0028's boot refusals.

The feature `validator` of `seampact-runtime` adds `violations_from(&ValidationErrors, table)`, for an app that keeps that crate inside its method. `validator` names Rust fields, even with serde renames, so `rules.rs` carries a table of wire names, looked up by path: a field name alone would mix two nested types. The app derives `Validate` on its own struct, with the generated field names; a path the table lacks points at its nearest known parent, and so do a map's entry, since `validator` numbers entries without giving their keys, and a union's member, which depends on the variant. The table is a graph of `static` values, so a type that contains itself has one. A rule on the whole input points at the body, or at the first part when there is none. Rejected: `ValidationErrors` as the return type, which imposes the crate and its minimum Rust on every app. The version of `validator` is part of the crate's public API: a later incompatible one gets a second feature beside this one.

### The boot check

A missing operation, hook or store is a compile error. `router(..)` and `TasksRoutes::new(..)` check the rest and return a `BootError` that lists every problem: the runtime and adapter versions, and a missing or malformed public origin under absolute URLs. The parameters the contract gives where it asks a right or a rule are not read at start: the first request that needs them reads them, and parameters off their schema answer the api's 500, with the reason in the log.

axum lists no routes and actix-web's listing is experimental, documented as not for production, so there is no framework-route check. As [ADR 0030](0030-nextjs-target.md) "The boot check" states for Next.js, the `axum` target and the `actix-web` target are each a named exception to CHK-062 (its framework-route part) and CHK-063, which says nothing of another Rust target.

### Options

| Option | Where | Default | Effect |
|---|---|---|---|
| `catchAll` | target entry | `true` | axum: writes `not_served`. actix-web: registers the base-path 404. `false` leaves unknown paths to the app |
| `public_origin` | `Options` | none | required under absolute URLs, refused otherwise |
| `client_address` | `Options` | the connection's peer | the address a throttle keys on; an app behind a proxy sets it |

`Options` is a type of the adapter crate, not of `seampact-runtime`, since `client_address` receives the framework's own request: `&axum::http::request::Parts`, extensions included, or `&actix_web::HttpRequest`.

`responses`, `bodyValidation` and `frameworkEtag` have no subject here and are refused by name: the boundary writes every reply from typed results, and neither framework adds an ETag.

The generated text is what `rustfmt` writes with its default style for edition 2024.

### Compatibility floors

| Floor | Value | Source |
|---|---|---|
| Rust, `seampact-runtime` and `seampact-axum` | 1.85, edition 2024 | spike build on 1.85.0; axum 0.8.9 declares 1.80, tokio 1.55.0 declares 1.85 |
| Rust, `seampact-actix-web` | 1.89 | actix-web declares 1.89 since 4.18.0 |
| Rust, feature `validator` | 1.88 | validator 0.21.0 declares it; stated on the feature, not on the crate |
| axum | 0.8 | 0.7 has another path syntax, which panics on 0.8 |
| actix-web | 4.18.2 | GHSA-qph8-7859-gq2f; an app that declares an older Rust would otherwise resolve to 4.17.0 |
| tokio | no floor above 1.54 | tokio 1.55 brings `parking_lot` 0.13, which needs Rust 1.95, through a feature `actix-rt` turns on |
| `sha2` | 0.10 | `sha2` 0.11.1 declares 1.88 |

An actix-web app on Rust 1.89 to 1.94 runs `cargo update tokio --precise 1.54.0`; Cargo does not find that version alone. The guide says so and CI builds it. Rejected: one minimum for every crate, since axum apps do not need 1.89.

### Refused by name or waiting

| Who | What | Fix |
|---|---|---|
| `generate`, axum and actix-web | `frameworkRoutes` on the entry (`frameworkRoutes.unsupported`), or `artefacts.bootCheck.frameworkRoutes` other than `false` (`artefacts.bootCheck.frameworkRoutes.unsupported`) | remove it; test `OPERATIONS` on actix-web |
| `generate` | `artefacts.bootCheck.hooks` at `warn` or `off` (`artefacts.bootCheck.hooks.<level>.unsupported`) | remove it: a missing hook does not compile |
| `generate` | `bootCheck: false` (`artefacts.bootCheck.unsupported`), until an app needs it | remove it |
| `generate` | `responses`, `bodyValidation`, `frameworkEtag`, the naming options, `handlers` other than `perResource` (`options.<name>.unsupported`) | remove the option |
| `generate` | a link on the entry (`link.kind.not-consumed`) | remove it: the target writes its own types and checks |
| `generate` | a literal segment with `{` or `}` (`path.segment.literal.unsupported`), or one a client sends percent-encoded (`path.segment.encoded.unsupported`) | rename the segment |
| `generate` | a segment that mixes a parameter and text (`path.segment.mixed.unsupported`): matchit 0.8.4 has no suffix, and actix-web is held to the same rule so that one contract serves both | `/{id}/archive` instead of `/{id}:archive` |
| `generate`, actix-web | more than 16 parameters in one path (`path.parameters.tooMany.unsupported`), where actix-web panics | shorten the path |
| `generate`, actix-web | two entries with equal or nested base paths that both keep `catchAll: true` (`path.base.shared.unsupported`) | set `catchAll: false` on one |
| `generate` | a rule proof read from a header (`rule.proof.placement.unsupported`): no route reads one, until a contract needs it | declare the proof in the body, or remove the operation from `operations` |
| `generate` | an input field right whose policy is `strip` (`fieldRight.inputPolicy.strip.unsupported`), until the first beta | set the policy to `reject`, or remove the operation from `operations` |
| `generate` | a sort key restricted by a right (`paging.sortKey.right.unsupported`) | leave the key out of `sortable`, or remove the operation from `operations` |
| `generate` | an operation with two page successes (`response.page.several.unsupported`): one page table per operation | keep one page response |
| `generate` | a header of a paging style whose name is no HTTP token or one the server writes itself (`Content-Type`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Cache-Control`, `ETag`, and `Link` when the style has `links`: `paging.header.name.unsupported`), or whose fixed value holds a control character (`paging.header.value.unsupported`): no page of the list could be answered as the contract says | correct the header in the style, or remove the operations that use it from `operations` |
| `generate` | absolute URLs (`urls.absolute.unsupported`), as the Node targets refuse them, until a later release, and typed extension values (`extensionKeys.unsupported`): both belong to the api, so no operation filter clears them | set `conventions.urls` to `relative`, or remove the `extensions` declarations and their values |
| `generate` | a right, rule or scope asked by callers of two principal schemas (`right.principals.unsupported`, `rule.principals.unsupported`, `scope.principals.unsupported`): a hook takes one caller type | give the identities one principal schema, or remove the operation from `operations` |
| `generate` | a right on a scope asked of another value than the resolved scope, or whose subject comes from the host, the subdomain, the client address or a resolver (`right.subject.source.unsupported`): the request of the hook holds the resolved scope, never an id. The same code refuses a right an operation requires whose subject is not a path parameter, the id of a scope or a member the principal always has: the query, the headers and the body are read after the hooks, and a guest has no principal | ask it of the resolved scope or of a path parameter, or remove the operation from `operations` |
| `generate` | a bucket key that is not a path parameter, the id of a scope of the operation, or a scalar or enum member of the principal (`bucket.key.unsupported`) | count one of those, or remove the operation from `operations` |
| `generate` | a denial whose delay header differs between the operations that ask one right or rule (`denial.retryHeader.unsupported`) | declare one header |
| `generate` | two items of one module, struct or trait equal after casing and the trailing `_` (`name.collision`) | rename one |
| `generate` | an operation with principal bindings (step 8 of the check order) or principal requirements (step 3), an upstream call, a feature other than `relationships`, or a `degradable` read (`principalRequires`, `bindings`, `upstream`, `features`, `degradable`, then `.unsupported`), as every server target does until a contract needs them | remove them, or the operation from `operations` |
| `generate` | `filteredBy` (`filteredBy.unsupported`), or a deadline budget, `budgetMs` or `deadlineHeader` (`deadline.unsupported`), until an app needs it | remove it, or the operation from `operations` |
| `generate` | `cache.etag` on an idempotent operation (`cache.etag.idempotency.unsupported`), which no contract can give, and a response header the handler answers named `ETag` on a route with `cache.etag` or `Cache-Control` on a cached route (`response.header.unsupported`): the router writes both itself | remove it, or the operation from `operations` |
| `generate` | a right on the member of a reply its `ETag` is written from (`fieldRight.entityTag.unsupported`): the header would tell the value to a caller who may not see it | version the operation by another member, or remove it from `operations` |
| `generate` | a member an operation never sends (`fieldRight.always.unsupported`), until a contract needs it | leave the member out of the operation's schema, or remove the operation from `operations` |
| `generate` | a right on a member of a reply asked of an id that is no text (`fieldRight.subject.type.unsupported`), until a contract needs it | make the id a string, or remove the operation from `operations` |
| `generate` | a right on a member of a reply that another variant of a union sends without the restriction (`fieldRight.union.unsupported`): the router finds the member by its pointer, so it would hide that one too | restrict it with the same right in both variants, rename one of the two members, or remove the operation from `operations` |
| `generate` | a right on a member of each item of a list or a map of the request (`fieldRight.pointer.items.unsupported`), until axum-3 | ask it of the list itself, or remove the operation from `operations` |
| `generate` | the other forms ADR 0012's [target obligations](0012-access-hooks/13-target-obligations.md) name | as that list says |
| the generated route, on the request | a nest or a scope around the contract routes | set the entry's `mount` |
| until the first beta | the parsed fields of a signature (timestamp, signatures) and the key, format, algorithm and payload of its scheme, which the authenticate hook of a signed identity does not get yet: it gets the raw body, and the comment of `raw_body` names the signature header, the encoding and the tolerance | parse and check the signature in the hook |
| waits for an app that needs it | form, multipart, download and redirect bodies; native access (`artefacts.accessHooks: false`); native OpenAPI annotations; `time` and `chrono` types; every IR form absent from the reference contract | |

A principal is held to the formats a request is: a format no reader checks in a request (`email`, `uri`, `date`) is refused in a principal too, by the same code (`scalar.format.unsupported`).

### The consumer and the proof

One sample app per framework, `scripts/consumers/targets/axum/` and `scripts/consumers/targets/actix-web/`. Each implements the traits of the tasks and tasksService apis, reads `PORT`, serves the suite's control routes and stops on SIGTERM. The proof is `seampact test server` green on each, on the floor Rust and on the latest stable, with:

- `cargo clippy --all-targets -- -D warnings` clean on the app and on a second crate that points `out` at itself, and `rustfmt --check` clean on the golden;
- a test that a secret held by each kind of type in ADR 0023's "Redaction" is absent from `{:?}`;
- the cancellation cases of the spike table, as tests of the adapter crates, with the reply stored when the request is cancelled during `complete`.

### Delivery

Each lane is one PR, in this order.

| PR | Delivers | Proof |
|---|---|---|
| rust-1 | the `rust/` workspace and `seampact-runtime`: neutral types, raw match, decoding, rendering, the store trait and the guard, the `validator` feature; Rust in the naming list and vectors | unit tests of each step; the naming vectors and the shared digest vectors; builds on 1.85, and on 1.88 with the feature |
| axum-1 | the shared Rust generator library and the axum target: types, validation, traits, router, refusals; a golden of the reference contract | the golden compiles on 1.85, clippy and rustfmt clean, in both layouts |
| axum-2 | `seampact-axum`, the sample app, `docs/backend/axum.md`, the lane's workflow | the suite on the core operations; the timeout and disconnect tests, `complete` included |
| axum-3 | paging, throttle, cache and version headers, field rights, signed routes, relays, absolute URLs, a signed-webhook helper | the suite over every operation, with an empty refusal list; the redaction test |
| actix-1 | first the fallible constructor with per-worker state, then `seampact-actix-web` and the actix-web target | a compiled app holding an `Rc` per worker and one store for all; the golden on 1.89 with tokio 1.54 |
| actix-2 | the sample app, `docs/backend/actix-web.md`, the workflow | the suite over every operation; the `OPERATIONS` test; the shutdown test |

The core of `seampact-axum` (body read, conversions, panic catch, spawner, `Options`) comes with axum-1, since the router cannot run without it.

The hooks of axum-1 already take the throttle bucket type of the runtime; the throttling itself comes with axum-3.

If actix-1 shows that the constructor cannot work as written, this ADR is amended before the lane goes on.

## Sources and spike

The spike ran on rustc 1.99.1, axum 0.8.9, actix-web 4.24.2, tokio 1.55.0 and validator 0.21.0, over HTTP/1.1, outside the repository and not kept. Its check order was approximate.

| Case | Result |
|---|---|
| synchronous steps under both frameworks; an actix-web handler and hook holding an `Rc` across `.await` | served |
| axum `TimeoutLayer` during the handler; during `begin`, already recorded; during `complete` | released; released; still held, as wanted then. The design now runs `begin` and `complete` in tasks of their own ("Idempotency"), which axum-2 proves |
| client disconnect on axum; on actix-web | the future dropped and the claim released; the handler completed and its reply stored |
| actix-web shutdown, release spawned on the worker; on the system arbiter | never released; released only when `main` lives on for a moment |
| the same files as a module and as a crate, clippy with `-D warnings` | clean, with the two `allow`s in the module layout |
| runtime and axum app on 1.85.0; actix-web app on 1.89.0 with tokio 1.55, then 1.54 | built; refused by `parking_lot`, then built |

Probed later, outside the repository, on the same axum, matchit and actix-web versions:

| Case | Result |
|---|---|
| two structs of one name in one module | rustc E0428 |
| axum, `GET /v1/t/{a}` and `PATCH /v1/t/{b}` as two routes | panics at start on the route conflict |
| actix-web, the same two paths as two resources | starts; `PATCH /t/1` answers the first resource's 404 |
| axum, an empty middle segment; an empty last segment | matches; reaches no route |
| actix-web, `/v1/{rest}*` on `/v1`; a catch-all on `/v1` before an api under `/v1/admin` | no match; hides it |
| `serde_json::Value` on a duplicate member | keeps the last |

Read in the sources of the versions above, not run: axum's `Allow` on a fallback, matchit's missing suffixes and actix-web's path decoding.

Not run: the fallible constructor with per-worker state ("Placement on actix-web"); a panic; HTTP/2 disconnects; the associated types and `not_served` as written above; the store argument, the result and rule types, `complete` in its own task and routes grouped by shape; the codegen of either target.

## Consequences

- The app's `Cargo.toml` gains the framework's seampact crate, `seampact-runtime`, `serde` and `serde_json`. In the module layout the app's lints read the generated code.
- An axum disconnect or timeout cancels the handler; one that must finish spawns its work.
- Laravel Rust and Laravel Go are later adapters, each on its language's runtime, designed once each ships a stable release; nothing of them is designed here.
- ADR 0007 gains Rust, ADR 0012 the two placements and a mount refusal at the first request, ADR 0025 the crates and ADR 0031 the crates.io registry. Each note lands with the lane that delivers it.

## Traceability

- FRs: FR-5, FR-14, FR-16, FR-25, FR-35; CHK-062, CHK-063; amendments [A36](../decisions.md#a36), [A41](../decisions.md#a41), [A45](../decisions.md#a45), [A47](../decisions.md#a47).
- ADRs: 0003, 0007, 0012, 0020, 0023, 0025, 0028, 0030, 0031.
