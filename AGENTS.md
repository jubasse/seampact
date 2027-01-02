# Agent conventions

Repository conventions every agent follows. Your brief adds the task, the files you own, the base branch and the report path. It names one activity guide of `.agents/guides/` (implement, review, refactor, docs): read it when the activity starts, and its last section again before you hand back. The agent types are in `.claude/agents/`.

## Before you start

<!-- codebase-map -->
- Code map: `codebase-map query 'invoice total,taxRate src/' -e ts,rs`. Use it when you know the subject but not the name, to find where a name is declared, and before writing a helper that may exist. Usages, exact text, tests: rg.
  Commas separate items (max 8, one call), spaces join words, a word with `/` narrows to a path; a path alone lists the directory, or the declarations of the file.
  Rows, best first: `file  header  name:line`, then `# path:start-end  title` = a doc section to read alone. Never read the .tsv files.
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
- The lane runs the affected tests; the lead runs the full gate before landing. A brief that wants the full gate from the lane says so.
- CI is the full gate: lint, format, checklist and the target matrix run there, not locally. A CI failure on your branch comes back to you as a follow-up.
- The pre-commit hook (installed by `pnpm install`) refuses added lines citing `LD-<n>` or `.work/`, then formats and lints with biome the staged files it handles; a file that also has unstaged changes is skipped, so stage whole files.
- A test failure is a flake only once that test passes alone (name it in the hand-back); otherwise it is a failure.
- Stop on a classifier refusal and report it; never work around it.

## Files

- Edit only the files your task owns. A needed change elsewhere goes under "For the lead" in your report.
- Shared files change only in lead or seam PRs: root `package.json`, `pnpm-workspace.yaml`, `tsconfig.base.json`, `biome.json`, `.github/workflows/ci.yml`, the `exports` of `packages/core/spec`, `packages/core/spec/src/ir/**` and `packages/core/spec/schemas/ir/**`, `docs/conformance/checklist.yaml`, `README.md`, the agent types in `.claude/agents/`, the guides in `.agents/guides/`, `docs/agents/orchestrator.md`, this file.
- A lane adds its CI jobs in its own `.github/workflows/<lane-id>.yml`, built on the shared actions of `.github/actions/` and ending with a `lane-aggregate` job that needs every other job, its required check (CONTRIBUTING.md, "CI").
- The IR is change-controlled (ADR 0005): an IR change is asked of the lead, never worked around.
- No committed comment, doc or test string points into `.work/` or another git-ignored path, and none cites a lead decision id (`LD-<n>`); `.claude/agents/` and `docs/agents/orchestrator.md` are the exception, since they name the lead's working files.

## Long tasks

- First context alert: commit what is green, update your report's resume state (done, next, files understood, files left to edit, estimated calls left), then go on.
- Stop alert: stop. At most 5 more calls, only: one wait for a gate already running, commit what is green (save the rest as a patch in your scratch directory, never `git stash`: worktrees share it), update the resume state, hand back "continue"; the lead decides what follows. No edit, fix, new gate or test run, or reading; being almost done is no exception.
- The alerts set the sizes; no other text gives a figure for them.
- Resumed: read the resume state, `git diff --stat` against the base, and only the files you edit or review.

## Hand-back

- Each "done" or "fixed" you report rests on a command you ran in this session.
- Hand back the lines the prompt asks for; details go to your report or review file.

## Shell output

- Batch independent reads, searches and checks in one message (read the 3-5 files a step needs at once), chain shell steps with `&&`, and print only what you will use.
- Reading: chain `rg`, `sed -n` and others in one command when it saves calls, by range and with a bounded output. Use Read for a range you then change with Edit.
- Changing: Edit or Write, sent with the check that proves it; for many sites, a script that asserts each match count and fails on a miss. `sed -i` only for a checked rename: whole word, then an `rg` count and the compiler.
- A file over 300 lines: its outline first (`rg -n` on the declarations), then the range.
- A long run writes its full log and its exit code to a file, so that a cut run is read, not repeated.

## Development phase (A47)

- Reach the version's end-to-end slice first; do not add `docs/conformance/proofs/` entries or per-branch fixtures.
- Proofs come in the version's testing phase, before its release: point to an existing unit test, http suite case or CI job first (`rg` the checklist id); write a new one only when none covers the behaviour.
- Unit tests for bricks that will not move (IR format, YAML reader, naming); other code is covered by the end-to-end slice; a bug fix still gets a test that failed before.
- A case no consumer needs yet is refused by name with a diagnostic, never modelled.

## Rust (0.1.0 port)

- Rust work follows [PORTING.md](PORTING.md) and the skills `seampact-rust` (how Rust is written here) and `seampact-rust-port-ts` (the port procedure).
- Toolchain from rustup (`export PATH=$HOME/.cargo/bin:$PATH`); the target dir stays inside your worktree (`unset CARGO_TARGET_DIR RUSTC_WRAPPER`).
- The gate of a Rust change is PORTING.md section 8 plus the oracle (`cargo xtask gate`), run by the lead before landing on `feat/rust-core`.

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
