Test consumers of the packed packages: each builds a target's app from a template and overlays, generates, typechecks and runs the HTTP suite against it.

Each run needs `SEAMPACT_BIN`, the absolute path of the `seampact` binary (`cargo build -p seampact-cli`), which generates and checks. The packed packages are what the app imports at run time (`packages/runtime/*`, the adapters and the convention packs), the runtimes and adapters at the binary's version in the tarballs only, as generated code refuses a runtime of another version.

Each run: build, pack, assemble a consumer from the template and a target overlay after its chain of base overlays (each `overlay.base` lists its bases one per line, each base's own chain first, of any depth, never a cycle), then install, generate, check (clean, then after a hand edit of a generated file, which must name that file), typecheck and test it (scripts/consumers). Consumer sources use `.mts` so the monorepo's own typecheck and test globs leave them to the consumer, where they are checked.

`--validators <id>` (default `zod`) picks the validator library a consumer generates with, from `validator-choice.ts`. `--pack <name>` builds a server consumer from the reference contract with `@seampact/pack-<name>` applied (its golden case, `fixtures/golden/pack-<name>/`), copies the `pack/` overlay last and runs that pack's suite profile in place of the target's own profiles, reporting to `reports/http-suite-pack-<name>.json`.

The test step runs `seampact test server` from the same binary and writes one report per profile (`default`, `hand-written` and `boot`), keyed by checklist id and naming the target (`.seampact-target`), to `reports/http-suite-<profile>.json` in the consumer. `test/server-suite.mts` runs the command, once for the HTTP profiles and once for `boot`, and makes one test of each case of its reports: passed, or refused for a reason the case names or the consumer's expectations name. Those are its refusals (`test/suite-refusals.mts`, to which an overlay adds in `test/target-suite-refusals.mts`) and where its rule library points the `input-rules` issues (`test/target-input-rule-pointers.mts`), passed as the file of `--expectations`. The HTTP profiles run against the server the overlay starts, and `test/serve-entry.mts` serves the variant apps some cases need; each boot case starts `test/boot-entry.mts` under `tsx` in a process of its own with a misconfigured variant (`src/boot-variant.mts`), which the template's hooks and each overlay's handler registration apply.

Each overlay serves the suite's control routes beside the contract routes, from the template's `src/suite-control.mts`; the template's hooks and handlers answer from the script a case loads and record each authenticate and decide call. The routes' paths, the script format, the hook names and the boot variants an app implements are in the template's `src/suite/`.

The `front` overlay adds a Vitest browser project on Playwright Chromium, whose headless shell the run installs; when the base overlay provides `test/server.mts`, its config starts that server, proxies the apis' base paths and the control routes to it from the page's origin, and provides its URL and credentials to `test/front/*.browser.test.*`; `front-fetch` (on `hono`, `front` and `fetch-client`) drives the generated fetch client there.

The `fetch-client` overlay runs the client suite of `seampact test client` over that client, through a Node driver (`test/client-driver.mts`, whose `test/client-under-test.mts` an overlay replaces to drive another client) and the same binary. Its `test/client-shapes.test.mts` generates the clients of `client-shapes/` and drives them against a canned server, for what the client cases do not reach; an overlay that drives another client replaces `test/client-shapes-under-test.mts` and `client-shapes/seampact.config.yaml`. The `front-queries` overlay (on `fetch-client`) replaces that module to call each step through TanStack Query options generated over the fetch client, a read with `fetchQuery` and a write with a `MutationObserver`, taking the library's classes from the consumer's `test/query-library.mts`. `front-axios` (on `hono`, `front` and `fetch-client`) drives the generated axios client there, with a header and a request interceptor set on the app's own instance, and runs the client suite over the axios clients.

The `vite` overlay (on `front`) adds Vite and builds the consumer's app for production.

The `react` overlay (on `vite`) adds React and the stricter tsconfig of a default Vite React TypeScript app; `react-tanstack` (on `hono`, `react` and `front-queries`) generates TanStack Query options and hooks over the fetch client, drives them in the browser against the Hono server and runs the client suite over its query and mutation options. `react-swr` and `react-rtk` (each on `hono` and `react`) do the same with SWR hooks and the RTK Query api; the compatibility matrix tests React 19 on `react-tanstack`, and `@tanstack/react-query` 5, `swr` 2 and `@reduxjs/toolkit` 2 with `react-redux` 9 on their own overlays.

The `vue` overlay (on `vite`) adds Vue 3 and `vitest-browser-vue`; `vue-tanstack`, `vue-pinia-colada` and `vue-fetch` (each on `hono` and `vue`) generate Vue Query, Pinia Colada and plain fetch composables over the fetch client and drive them in the browser against the Hono server; `vue-tanstack` also stands on `front-queries` and runs the client suite over its query and mutation options.

The `angular` overlay (on `vite`) adds Angular 22, compiled in the page by its JIT compiler with no build step; `angular-fetch` (on `hono`, `angular` and `fetch-client`) generates the Angular api service over the fetch client, sending through `HttpClient`, drives its readers and mutations in the browser against the Hono server, and runs the client suite in Node over the fetchers of its services, on a real `HttpClient` with its fetch backend. `angular-ngrx` (on `hono` and `angular`) generates the NgRx action groups and effects over that service and dispatches them through the app's own store and reducer.

`front-msw` (on `front` alone) generates MSW handlers and runs the fetch client against them with no server, in its own node project under `setupServer` and in the browser project under `setupWorker`, with its own Vitest config and tsconfig that leave out the template's server tests. `angular-ngrx-signals` (on `hono` and `angular`) generates the Signal Store features over that service and composes them into the app's own `signalStore`.

The Spring Boot, Laravel, Symfony, API Platform and FastAPI consumers are built by their own scripts (`targets/spring-boot/README.md`, `targets/laravel/README.md`, `targets/symfony/README.md`, `targets/api-platform/README.md`, `targets/fastapi/README.md`); `served-app.ts` starts their server process on a free port for their suite. The Python consumers share `python/` (`python/README.md`): the hash-pinned install from built wheels, the uvicorn and gunicorn launchers, the boot runner and the suite doubles behind the control routes.

## A Python test consumer outside the repository

The recipe for a fresh FastAPI project in `~/Dev/test-seampact-fastapi` (ADR 0011 "Unpublished installs for test consumers"), as a user installs it. Build the binary once (`cargo build -p seampact-cli`) and name it in `SEAMPACT_BIN`, which `build-wheels.sh` packs into the `seampact-compiler` wheel; no step needs Node.

```sh
repo=~/Dev/seampact
work=~/Dev/test-seampact-fastapi
export SEAMPACT_BIN="$repo/target/debug/seampact"
mkdir -p "$work" && cd "$work"

# One wheel per package, then the third-party requirements pinned by hash from the lock file.
"$repo/scripts/consumers/python/build-wheels.sh" "$work/wheels"
"$repo/scripts/consumers/python/requirements.sh" requirements.txt seampact-fastapi generate uvicorn

# A new virtual environment: the requirements from PyPI by hash, then the seampact wheels with no index.
"$repo/scripts/consumers/python/install.sh" venv requirements.txt wheels 'seampact-fastapi[generate]'
git -C "$repo" rev-parse HEAD > .seampact-commit

# Generate from the reference contract's local YAML (the binary is pinned by path and hash) and check it.
"$repo/scripts/consumers/python/local-yaml.sh" projects venv "$SEAMPACT_BIN" seampact-fastapi
```

`projects/fastapi` is the generated project (`seampact.config.yaml`, `pyproject.toml` with `[tool.seampact.binary]`, `generated/`, `openapi/`). To serve a full app, `targets/fastapi/assemble.sh` builds the sample app from a bundle (`targets/fastapi/README.md`); DRF takes the same steps with `seampact-drf` and `targets/drf`. To run the channel smoke by hand, start `scripts/dist-smoke/cli.ts serve --work <dir>` and run `scripts/consumers/python/channel-smoke.sh <new dir> venv <its JSON line saved to a file> seampact-fastapi`.
