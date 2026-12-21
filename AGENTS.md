# Agent conventions

Repository conventions every agent follows. Your task prompt adds the task, the files you own and the report path. The rules of one role (implementer, reviewer, mechanical, refactor, writer) live in `.claude/agents/seampact-<role>.md`; a general-purpose agent that takes a role reads that file first.

## Before you start

<!-- codebase-map -->
- Code map: `codebase-map query invoice total,taxRate crates/,crates/ir/src -e ts`, run alone before any rg, every item in one call (max 8) -> per item `## item (shown/total)`, then rows `score  file  header  symbol:line` (a dir item: `dir|file  path  header`), then `# path:start-end  title` = a doc section to read alone:
  `## invoice total (3/3)` `42 src/billing/invoice.ts  Invoice totals.  computeTotal:40` `# docs/billing.md:120-180  Invoices` `## taxRate crates (5/14)` ...
  In an item a space ANDs words and a word with `/` narrows that item to a path (`taxRate crates/`, not `taxRate,crates`); a path alone as an item lists the dir; `-e` applies to all items. Declarations and headers only: follow `#` lines; never read the .tsv files. Every site: full `rg -l`/`rg -c`, never head.
<!-- /codebase-map -->
- Product decisions are in `docs/decisions.md` (cited as `A<n>`), design in `docs/adr/`.
- Read a decision by grepping its anchor (`rg -n 'id="a44"' docs/decisions.md`), then the lines after it; never read `docs/decisions.md` whole.
- Read the grammar and the IR by section file: `docs/grammar/` (ADR 0002, one `<NN>-<slug>.md` per section NN, plus `example.md`) and `docs/ir/` (ADR 0004, same naming). The ADR keeps the summary and a section-to-file table.
- Run `pnpm install --frozen-lockfile` first.

## Git

- Git flow ([A44](docs/decisions.md#a44)): `feat/<feature>` from develop, squash-merged into develop; `release/<version>` and `hotfix/<version>` as A44 and `CONTRIBUTING.md` describe.
- Never commit on develop or main, never push, never open a PR, never use `--no-verify`. The lead pushes and merges.
- Commit each green step on your branch. Message: one imperative English sentence ending with a period, a body only for a reason, then the trailer lines your task prompt gives.

## Gates

- Local gate: the affected tests (`pnpm vitest run <paths>`) and `pnpm typecheck`; for `jvm/`, `./gradlew :<module>:test` there; for `python/`, from `python/` with `UV_PYTHON_INSTALL_BIN=0`: `uv run --locked mypy` and `uv run --locked pytest <paths>`. Before hand-back, also `pnpm exec eslint` on the `.ts` files you touched: the pre-commit hook runs biome only, and eslint rules (blank lines between statements) fail CI.
- CI is the full gate: lint, format, checklist and the target matrix run there, not locally. A CI failure on your branch comes back to you as a follow-up.
- The pre-commit hook (installed by `pnpm install`) refuses added lines citing `LD-<n>` or `.work/`, then formats and lints with biome the staged files it handles; a file that also has unstaged changes is skipped, so stage whole files.
- A test failure is a flake only once that test passes alone (name it in the hand-back); otherwise it is a failure.
- Stop on a classifier refusal and report it; never work around it.

## Files

- Edit only the files your task owns. A needed change elsewhere goes under "For the lead" in your report.
- Shared files change only in lead or seam PRs: root `package.json`, `pnpm-workspace.yaml`, `tsconfig.base.json`, `biome.json`, `.github/workflows/ci.yml`, the `exports` of `packages/core/spec`, `packages/core/spec/src/ir/**` and `packages/core/spec/schemas/ir/**`, the derivation table `packages/core/compiler/src/derivations/table.ts`, `docs/conformance/checklist.yaml`, `README.md`, the agent types in `.claude/agents/`, `docs/agents/orchestrator.md`, this file.
- A lane adds its CI jobs in its own `.github/workflows/<lane-id>.yml`, built on the shared actions of `.github/actions/` and ending with a `lane-aggregate` job that needs every other job, its required check (CONTRIBUTING.md, "CI").
- The IR is change-controlled (ADR 0005): an IR change is asked of the lead, never worked around.
- No committed comment, doc or test string points into `.work/` or another git-ignored path, and none cites a lead decision id (`LD-<n>`); `.claude/agents/` and `docs/agents/orchestrator.md` are the exception, since they name the lead's working files.

## Long tasks

- At the 150k alert: update your report's resume state (done, next, files understood, files left to edit, estimated calls left), then go on.
- At the 250k alert or 200 calls: stop. At most 5 more calls, only: one wait for a gate already running, commit what is green (stash the rest, named), update the resume state, hand back "continue"; the lead decides what follows. No edit, fix, new gate or test run, or reading; being almost done is no exception.
- Resumed: read the resume state, `git diff --stat` against the base, and only the files you edit or review.

## Hand-back

- Each "done" or "fixed" you report rests on a command you ran in this session.
- Hand back the lines the prompt asks for; details go to your report or review file.

## Shell output

- Batch independent reads, searches and checks in one message (read the 3-5 files a step needs at once), chain shell steps with `&&`, and print only what you will use.

## Development phase (A47)

- Reach the version's end-to-end slice first; do not add `docs/conformance/proofs/` entries or per-branch fixtures.
- Proofs come in the version's testing phase, before its release: point to an existing unit test, http suite case or CI job first (`rg` the checklist id); write a new one only when none covers the behaviour.
- Unit tests for bricks that will not move (IR format, YAML reader, naming); other code is covered by the end-to-end slice; a bug fix still gets a test that failed before.
- A case no consumer needs yet is refused by name with a diagnostic, never modelled.

## Rust (2.0.0 port)

- Rust work follows [PORTING.md](PORTING.md) and the skills `seampact-rust` (how Rust is written here) and `seampact-rust-port-ts` (the port procedure).
- Toolchain from rustup (`export PATH=$HOME/.cargo/bin:$PATH`); the target dir stays inside your worktree (`unset CARGO_TARGET_DIR RUSTC_WRAPPER`).
- The gate of a Rust change is PORTING.md section 8 plus the oracle (`cargo xtask gate`); PRs to `feat/rust-core` have no GitHub CI.

## Code style

- Airy code, blank lines between steps; max 3-4 nesting levels: early return, else extract a function.
- Long precise names (`pendingInvoiceTotal`, not `data`); function names make comments unnecessary.
- Comments: short, plain, only for non-obvious logic or reasons. No emoji or symbols.
- Match surrounding style; minimal diffs; no speculative abstraction, dead or commented-out code.
- One concept per file: its types, interfaces, enums, classes and functions together; one shared helper, never a copy.
- No swallowed errors (empty catch, silent fallback): say what failed and the fix.
- No `any` or forced casts; named constants, no magic values or boolean flag params.
- Bug fix = test failing before; test behaviour, not implementation.
- When you modify a file, apply these conventions to the code you touch.
