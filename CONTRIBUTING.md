# Contributing

## Setup

Requirements: Node 24 (see `.nvmrc`) and pnpm 12 (pinned by `packageManager`; `corepack enable` selects it).

For `jvm/`: JDK 21 and 25. Gradle runs through `jvm/gradlew` on the newest, `-PtestJdk=21` or `25` picks the test JDK, and the foojay resolver provides a missing one.

For `python/`: Python 3.12 or later and [uv](https://docs.astral.sh/uv/), installed with `pip install uv==0.13.6` or the official installer at that version (python/pyproject.toml pins `required-version`). Set `UV_PYTHON_INSTALL_BIN=0` so uv adds no `python` links to `~/.local/bin` when it installs an interpreter. Then, from `python/`:

```sh
uv sync --locked --all-packages
```

The Python gates, run from `python/` (CI runs them on Python 3.12 and the latest):

```sh
uv run --locked ruff check
uv run --locked ruff format --check
uv run --locked mypy
uv run --locked pyright
uv run --locked pytest
```

`pytest <package>/<tests-dir>` runs one package, for example `pytest fastapi/fastapi_tests` or `pytest ir/tests`. Each Python target also has an end-to-end consumer under `scripts/consumers/targets/<target>/` (`fastapi`, `drf`), run by `.github/workflows/p7-<target>.yml`: it installs the wheels `scripts/consumers/python/build-wheels.sh` writes (every member but `seampact-compiler`) into a Python without Node, generates, then runs the HTTP suite with `pnpm vitest run --config scripts/consumers/targets/<target>/suite/vitest.config.ts`. Read the workflow for the exact steps.

For `php/`: PHP and [Composer](https://getcomposer.org/); the versions are in the `p6-php-core.yml` and `p6-laravel.yml` workflows. Then, from `php/<name>` (`ir`, `hooks`, `signed-webhooks`, `codegen`, `laravel`, `symfony`):

```sh
composer install
vendor/bin/phpunit
vendor/bin/phpstan analyse --no-progress
```

The JVM gate of one module is `./gradlew :<module>:check`, run from `jvm/` (for example `:seampact-hooks:check`).

The front consumer tests download Playwright's Chromium headless shell on their first run, into `~/.cache/ms-playwright`.

```sh
pnpm install --frozen-lockfile
```

## The gate

```sh
pnpm gate
```

It runs typecheck, lint, the format check and the tests, and fails on any error. `pnpm format` rewrites files to the expected style. Two git hooks live in `scripts/hooks/`; run `sh scripts/hooks/install.sh` once in each clone to make git use them (it sets `core.hooksPath`; worktrees share it). Pre-commit refuses added lines that cite a maintainer decision id or point into the maintainers' git-ignored working folder, then formats and lints the staged files with biome (a file with unstaged changes is skipped, so stage whole files) and, when `codebase-map` is installed, refreshes the agent map for the staged files. Post-commit unstages map files a partial commit left in the index. A narrower run while you work is `pnpm vitest run <paths>`, `pnpm typecheck` and `pnpm lint` (which does not check format: `pnpm exec biome check <files>` does).

The `checklist` job runs `node scripts/checklist/cli.ts check` (the conformance checklist, its proofs and the workflows' job names); run it before a PR. `node scripts/package-rules/cli.ts` checks the package manifests and READMEs.

### Agent map

`.codebase-map/` holds a generated map of the code that coding agents query (`codebase-map query`); it is committed. Install `codebase-map` once per machine so commits keep it current: `MISE_GITHUB_TOKEN=$(gh auth token) mise use -g github:jubasse/agent-tools@0.5.1` (the release is private). Without it commits still work, the map just goes stale: `codebase-map refresh --all` rewrites it, and `codebase-map refresh --check` says whether it is current.

## Conventions

- Git flow: never commit directly on `develop` or `main`; both are protected. The required checks of `develop` are in strict mode: a pull request merges once `ci`, `checklist` and one check per lane (for example `native-ir`, `laravel`, `fastapi`) pass on top of the current `develop`. When `develop` moved, update the branch first; the fast tier makes that rerun short. There is no merge queue: GitHub offers one to organizations only.
- Dependencies are pinned to exact versions; GitHub Actions are pinned by commit SHA with the version in a comment.
- Add a changeset (`pnpm changeset`) for a change that affects a package's version. Releases are cut from `release/<version>`.
- Toolchain choices are recorded in `docs/adr/0001-toolchain.md`.
- The main design decisions and their ADRs are listed in [docs/design-decisions.md](docs/design-decisions.md).
- The compiler flow, the folder layout and the recipes for a compile rule, an IR member, a target and a pack are in `ARCHITECTURE.md`.

## Git flow

- Features: branch `feat/<feature>` from `develop`, open a pull request to `develop`, squash merge. The same holds for `fix/`, `chore/` and `docs/` branches.
- Integration batch: several ready pull requests may land together through one integration branch from `develop`, with one commit per pull request ("<title> (#n)"). Its pull request runs CI once and merges with a merge commit, so `develop` keeps one commit per pull request; the batched pull requests are then closed with a pointer. Rebase merging is disabled.
- Releases: branch `release/<version>` from `develop`, open a pull request to `main`, merge commit. Then merge `main` back into `develop` (merge commit).
- Hotfixes: branch `hotfix/<version>` from `main`, open a pull request to `main` (merge commit). Then merge it back into `develop` (merge commit).
- `develop` is the default branch until 1.0; from 1.0 it is `main`.

## Release

Maintainers: see [Release](docs/maintainers/release.md).

## CI

- Each lane has its own workflow. A job first checks what the pull request changed; jobs it does not touch are skipped in seconds. The lane's last job is its required check.
- CI runs in two tiers. A pull request to `develop` gets the fast tier: `ci`, `checklist`, and for each lane the change really touches, its unit jobs on one version and one consumer per family (Express, React, FastAPI, Laravel, Spring Boot) on Linux. The other members of a family run on a pull request only when their own code changes.
- The push to `develop` after the merge runs the full tier: the fast rows, the queue rows (jobs named `-queue`: Windows, floor versions, the other consumers, the five-platform binaries), the `release` dry run, and the post-merge rows (slow rows that rarely break). A queue job skipped on a pull request passes its required check. (No merge queue exists, so these rows run on the push, after the merge; a failure there is fixed forward.) Each push to `develop` runs in its own concurrency group: a newer push never replaces a pending one, whose diff no other run would test. To run the full tier before review, use "Run workflow" on your branch.
- Drift rows run every night against the latest releases, and the nightly also runs every row of every lane. When a run on `develop` fails, `ci-watch` opens an issue, and the next pull request fixes it forward. A failed nightly is first rerun once, so a registry outage does not open one.
- Every workflow that reports a required check also runs `on: merge_group`, inert today and ready if the repository moves to an organization with a merge queue; a merge group would run the full tier. `scripts/ci/merge-queue.test.ts` holds the list of required checks and fails when one is missing.
- `checklist` lints every workflow with actionlint.
- A new workflow reuses the shared actions in `.github/actions/`: `lane-changes` and `lane-aggregate` for the change filter and the required check, `compiler-binary` for the compiler binary, `gradle-retry`, `composer-cache` and `maven-cache` for downloads.
- A pull request to a `feat/**` branch, and a push to `feat/rust-core`, run one workflow, `ci-fast.yml`: Linux only, the touched parts only, one binary built once for the sample apps. Its required check is `ci fast`. Only a push saves its Rust and Gradle caches.
- `cargo xtask ci` holds the logic of that fast tier, so that the workflow only calls it. `ci plan --base <revision>` (or `--all`, when there is no revision to compare with) names what a change needs checked, from the table of `xtask/src/ci/selection_table.rs`; a path no row matches selects everything. `ci checks [<step>..]` runs the read-only steps of `cargo xtask gate`, `ci test` its test step on the planned crates, `ci oracle` one oracle run per planned word, and `ci binary --out <file>` the release build. `ci app <name> --binary <file>` builds and checks one of the sample apps the plan names (`node`, `react`, `fastapi`, `laravel`, `spring`) with the scripts of `scripts/consumers/`; it needs that app's toolchain and, except for `spring`, `pnpm install` run first. `fastapi`, `laravel` and `spring` also run the `static-checks.sh` of their target on the generated code, and `fastapi` on the DRF apps too. `ci typescript [<directory>..]` runs `pnpm typecheck` and vitest on the planned directories (every vitest test together is longer than the tier allows, so a change that selects everything runs only the type check, and the full suite runs on a pull request to `develop`), and `ci runtime <name>` the checks of a planned runtime library (`rust/`). `cargo xtask-light ci ...` builds without the compiler, for every command but `ci oracle`.
- Caches are saved by pushes to `develop`, the nightly and manual runs; pull requests and merge groups only read them. The repository has a 10 GB cache limit, and an entry a pull request saved would serve only that pull request. To refresh the caches without waiting for the night, run the workflow by hand on `develop`.
- The `ci` check runs typecheck, lint and the format check once, and the vitest suite in four parallel shards (`ci-shard (1/4)` to `(4/4)`); `ci` then merges their reports, writes the coverage summary, and fails if any shard failed or was skipped.
- Coverage: the pull request row of each language's unit job measures coverage per package (vitest in `ci`, merged from the shards, JaCoCo, pytest-cov, PHPUnit with pcov) and fails when a package falls under its floor in `scripts/coverage-floors/floors.json`, naming the package, the metric, the value and the floor; the job uploads the summary as a `coverage-*` artifact. When coverage rises, raise the floor by hand to the new value minus 1 point, rounded down: the check prints each package's value (`node scripts/coverage-floors/check.ts --format <vitest|coverage-py|cobertura> --summary <file>`; JaCoCo's HTML report for the JVM). A floor never goes down without the reason in the pull request.

## Dependencies

- Dependabot opens one grouped pull request per ecosystem each week (GitHub Actions, npm, uv, Composer), minor and patch releases only. A new major of a framework changes what seampact supports, so it is done by hand.
- Security updates come as soon as an advisory is published. A floor row tests the oldest version seampact declares, so a security update that would move it above that floor is closed, and its alert dismissed as test-only. The FastAPI guide explains this choice for Starlette, and [Supported versions](docs/supported-versions.md) gives the whole policy.
- `npm audit` runs nightly and on lockfile changes; Python runs `pip-audit` and PHP `composer audit`. An advisory that cannot be fixed here goes under `auditConfig.ignoreGhsas` in `pnpm-workspace.yaml`, with a comment saying why.
