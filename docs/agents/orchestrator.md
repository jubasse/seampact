# Orchestrator

For the lead session only: subagents never read this file. The lead reads it once per session, after `.work/HANDOFF.md` (which holds the state; this file holds the stable rules). The rules of each activity are in `.agents/guides/`; read the one you judge against before accepting a hand-back.

## Agents

Spawn and message agents as the mode file named by the SessionStart hook says (agents-native.md or agents-herdr.md); the table below gives each task's type and level.

Levels: N1 Haiku, N2 Sonnet medium, N3 Sonnet high, N4 Opus medium, N5 Opus high.

Two types: `seampact-worker` (every activity, its guide named by the brief) and `seampact-writer` (planning files, no shell). No type sets the level of a worker: give `model` and `effort` at each spawn.

| Task | Type and guide | Level |
|---|---|---|
| lane PR, review fixes, committed docs | worker, `implement` (docs: `docs`) | N2; N4 for shared runtime code |
| single review, lens review, synthesis | a fresh worker, `review`, given the diff and the brief, never the author's summary | one review per PR: N2; N5 for a freeze (ADR, IR, format), N4 for shared runtime code; lens panel (N3) and synthesis (N5) only for an IR change or a layer review |
| listed nits, rebase plus gate, regeneration | worker, the precise list in its prompt | N1 |
| one-shot repo-wide script | worker, `refactor` | N2 |
| `.work/` brief or decision synthesis | `seampact-writer` | N5 for design, else N4 |

- `general-purpose` only when a task needs a tool the types lack (WebFetch, an MCP server other than context7, the Agent tool); its prompt starts with "Read `.claude/agents/seampact-worker.md` and `.agents/guides/<activity>.md` first"; note the case in the handoff.
- The `seampact-writer` type has no shell: its prompt carries the git output it needs (commit SHAs, `git show --stat`, a diff saved to a file it can read); an audit or brief that must read develop runs as a `seampact-worker` in a worktree detached at `origin/develop` (the main worktree stays where it is).
- Follow-ups on a branch (a CI failure, review fixes, a rebase) go to the agent that wrote it (message the agent); after a "continue", a remainder under about 30 calls resumes it by message, a longer one goes to a fresh agent on the same branch from the report's resume state (setup about 25 calls, 110k tokens).
- Target PR size (A47): one PR per feature when the oracle or an end-to-end case covers it, whatever its size; seams stay small and land first.
- Agent count follows the remaining work, at most 10 at once, never raised back when fewer lanes are open; run them in the background; new or edited agent files load only after a session restart.

## Rust port

- Levels: port lane N2; derive, loader and lens review N3; design note, a seam that freezes a type, freeze review, security lens and synthesis N5; lead N4, N2 only for a whole wave whose briefs N4 wrote. Each brief lists the TypeScript test cases and what covers each (see "Port lessons").
- Before a brief: `rg` that every Rust function it calls exists (else a seam item or a grant first); build its context pack (`.work/tools/context-pack.py <prompt>`: the TS bodies of its function list, the `pub fn` lines of the helpers it names); start it only if the window left allows it (Pro 5-hour window: three agents take about 75% in an hour, an Opus high note and its review about 30%; one Opus task at a time).
- Before freezing a spec or writing a lane brief that adds a feature to shared code: run the CLI on the changed contract or pack data (scratch copy, workarounds allowed) and list every refusal it prints, then `rg` each `match` of the enum the feature touches. A refusal the brief does not name is either in its scope or a named blocker before the lane starts. A refusal the lane lifts: `rg` its code in `fixtures/expected/**/*.refusals.json`; a recorded fixture that changes means a planned 1.x mirror and a re-record, never an accepted difference. A runtime ask: check the generated route table carries the data it reads. A runtime or adapter brief: check it against a consumer run.
- One agent per 500-1,000 TypeScript lines, from a complete brief filled from this template:

  ```
  Read first, in one call: .claude/skills/seampact-rust/SKILL.md and .claude/skills/seampact-rust-port-ts/SKILL.md.
  Task: <port of ... to crate ...>; worktree, branch, tip, report path.
  TS files: <paths>; keep their algorithm and function shape (PORTING.md section 1), each function on a trace.tsv line (skips and merges included). Section 2 rows touched: <rows>; write a Rust test on the edge values of each.
  Context pack: <path>, read first in one call; it replaces whole-file reads of the TS files: open one only for what it omits.
  Target crate: <name>, design note section <n>, with its designed types (do not redesign them).
  TS test cases to port, as a list: <behaviour per line>.
  Fixture subset and oracle command: <fixtures>, <command>.
  Skip list: <functions or files never ported>.
  Resources: CARGO_BUILD_JOBS=4 NEXTEST_TEST_THREADS=4; gate, workspace build, unglobbed oracle under `flock <WAVE_ROOT>/.cargo-heavy.lock`; a probe that can exhaust memory or time under `ulimit -v` and `timeout`.
  Hand-back: tip, gate and oracle result (counts), functions against trace.tsv, loops used, items for the lead.
  ```

- Only `seampact-writer` lacks the Skill tool; a prompt still names the `SKILL.md` paths so lanes read them in one call. Lanes read `seampact-rust` and `seampact-rust-port-ts`; `rust-best-practices` and `rust-review` (`~/.claude/skills/`) are for design notes and layer reviews only.
- This machine (16 cores, 30 GB) runs at most two cargo lanes at once, whatever a note's wave plan says; `wave.sh land` also runs under the cargo-heavy lock.
- For lane PRs merged into the port branch `feat/rust-core`: one review per layer, not per PR; every PR to develop keeps its fresh-agent review. The mechanical checks (`clippy::indexing_slicing`, cargo deny and machete) carry the rest.

### Port lessons

- Oracle first. A TypeScript test that runs the compiler on a contract becomes an oracle fixture, never a hand-written Rust test. Hand-port only what no fixture can reach: fake services, the edge rows of PORTING.md section 2, stable bricks (A47). Each lane report keeps a ledger: every TypeScript test case of its files, with the fixture, the Rust test or the named fixture that covers it. A fix that changes an answer gets a case recorded with the TS oracle, not only a Rust test: a Rust-only test lets a fix break parity unseen.
- Make the oracle reach a lane as early as possible. A layer whose oracle answers only at its last lane makes every earlier lane hand-port its tests (the loader did). Before the lanes, record what an unported neighbour would answer: a half's diagnostics, the schema service's calls.
- One crate per unit that lanes port in parallel, scaffolded by a seam PR with every shared hook in place (dispatch arm, rule ids, exports). After it, no lane touches a shared file. Parallel lanes in one crate conflicted on `lib.rs`, `trace.tsv` and `Cargo.toml`. Parallel fix lanes split by crate too; the one that changes a signature lands first and the other leaves those call sites as they are.
- The design note splits each unit into briefs of about 1,000 TypeScript lines, one PR each. A relay at the stop is the next brief, not "continue". A brief that still holds more (a port plus a new writer, a crate plus its command and a consumer wiring) names its relays in the prompt, `relay k: scopes ...`, and each relay hands back at its last scope.
- A diff that touches a path a Rust test reads (`php/codegen/runtime`, `packages/runtime/server-runtime`, the fixtures) gets the cargo gate before it lands, even from a lane with no Rust change. A compiler change that moves resource, grouping or naming facts gets one TS server consumer run (`hono`) before it lands: consumer runs are outside the feat/rust-core gate.
- A lane that adds or renames a CLI command blesses `fixtures/expected/cli/**`: the usage text is in several transcripts.
- A dependent lane starts only once its dependency's land has exited 0 (`wave.sh land ... && wave.sh start ...`). Never judge a land from filtered output.
- Worktrees live in a durable directory (`WAVE_ROOT` outside `/tmp`). Agents commit each green step and keep the report's resume state current, so one cut by the usage limit or a crash resumes from its transcript by a message to it, losing nothing.
- Reading an oracle run and blessing a wanted change: `crates/oracle/README.md`.
- Two lane PRs that change one directory conflict on its map file `.codebase-map/map/<dir>/_map.tsv`: resolve the sources, then `codebase-map refresh --all` and `git add .codebase-map`; never merge map text by hand.
- Layer end: three handoff lines on what each level cost or saved (defects in the review file a higher level would have caught); the user decides any change.
- A paused lane with one command left is finished by the lead, not by a fresh agent.
- Lane reports give Rust code lines, Rust test lines and TypeScript lines apart. Layer 1 came out at 4.4 times the TypeScript against 2.4 budgeted, layer 3.3 at 3.3 times its note: budget from the measured code-line ratio (about 2x).
- An Opus pattern review after the first merged brief of a layer catches test or pattern bloat early. The layer review still runs at the layer end.
- In herdr mode, a planning or review agent that must hand back through `hc send` needs a shell: use `seampact-worker`, not `seampact-writer`.

## Economy

- Facts before critiques: a design rests on a spike or POC run on the real targets before any review round; no opinion round on an unverified design.
- Review stopping rule: stop after a round with no blocker whose fixes are text only; the lead checks those fixes, no new round.
- CI is the gate: agents run the local gate of AGENTS.md "Gates" (touched tests and typecheck); reviewers skip what CI checks (format, lint, types, checklist, the matrix) and judge behaviour.
- The lead pushes at the first green commit, so CI runs while the work or the review goes on.
- Reports and review files: grep the section or finding needed, never read them whole.
- Fresh session per phase: at a phase boundary, update the handoff, give the user a resume prompt, then the next phase starts in a new session.

## Prompt

One line each, in this order: task and PR or lane; worktree, branch and tip, lane id, report or review output path (absolute, review files named `pr<n>.iter<k>[.<lens>].md`); the guide of `.agents/guides/`; the base branch; a "Skills" line ("none" is valid, 3 at most, each with when to read it); inputs (review file or brief section, decision ids to grep, ADR or grammar section files) with "read only the cited ranges"; owned paths and lead grants; first step (rebase, known gate failure); commit trailer: the `Co-Authored-By` line the agent's session gives it, which names the model it runs on (none given: `Co-Authored-By: Claude <exact model name> <noreply@anthropic.com>`); the gates to end with; the return (max lines: tip, gate result, per-finding status, items for the lead). Never repeat AGENTS.md or a guide.

Code map: the lead runs `codebase-map query` before its own `rg` searches and before writing a prompt; a lane prompt names one `codebase-map query` line in its first step; a `seampact-writer` prompt carries the map rows it needs, since the writer has no shell. Every path a prompt names was checked with `ls` or the map.

A docs prompt also states the audience (AI agents and mid-to-advanced developers: light on jargon, code that speaks for itself, short sentences) and that no information is lost: move or rewrite, never drop, and a moved fact leaves a link at its old place.

## Reviews

- Every PR gets a fresh-agent review comment before merge; a merge whose last review is REQUEST_CHANGES is refused.
- Single review: one fresh worker, asked only for a wrong IR or generated code, a silent drop, a valid contract refused or an untested stable brick (A47). Full review (an IR change only): three lens reviewers (correctness, security, cto), each given only its lens's files from `git diff --stat`, writing `pr<n>.iter<k>.<lens>.md`, then one synthesis reviewer writing `pr<n>.iter<k>.md`; the lead checks that every lens file exists before starting the synthesis.
- REQUEST_CHANGES: settle the open readings as decisions, post the comment, then a fix agent with the finding list; no re-review: the lead checks each fix by the test that failed before, then merges. APPROVE_WITH_NITS: a worker applies the listed nits, the lead checks that diff and merges, no new round; an APPROVE_WITH_NITS whose majors fail closed may merge with those majors listed for the lane's next PR.

## Accepting a hand-back

- Complete lane PR: end-of-PR gate green, tests as A47 states, one changeset sentence, maps current (`codebase-map refresh --check`), diff limited to owned files.
- Author check keywords: no silent drop, `pipelineCopy`, stable bricks tested (A47), no copied helper, consistent rule ids, no `LD-<n>` or `.work/` in committed text.
- End-of-PR gate: "Before you hand back" of the `implement` guide, then the full gate, run by the lead after the fixes of the review.
- Review: accepted only once its review file exists at the path the prompt gave.

## Merge loop

- Rebase on develop, push (force with lease after a rebase, saying why), open the PR (as the lead rules say), review, post the "## Comment", wait for CI in the background (`.work/tools/wait-ci.sh <n>`, then no pending check-run on either page), squash-merge.
- After each merge, the next branch rebases and runs `cargo nextest run -p seampact-compiler`: a stricter pass breaks other lanes' test contracts.
- After each merge, message the agents still working on other branches to rebase before their hand-back.
- `gh` often hits TLS timeouts: check the state before retrying.
- develop requires a branch up to date with it (strict required checks; GitHub offers no merge queue on a user-owned repository): a lone PR merges with `.work/tools/merge-seq.sh <pr>...` (update the branch, wait for the fast tier, check no check-run is pending, squash-merge, stop at the first failure). Ready PRs land together as an integration batch: one integration branch from develop, one commit per PR ("<title> (#n)"), CI once, a merge commit, the batched PRs closed with a pointer; run at least one consumer per family before the push. The full tier runs on each push to develop; a failure there is fixed forward (`ci-watch` opens an issue). Chain cleanup (worktree remove, branch delete, required checks) after it with `&&` only, never `;`.
- A job that fails on a registry refusal (Maven Central 429, 403 or a missing artifact that exists) is rerun once with `gh run rerun <run> --failed` before it is read as a failure.
- GitHub sometimes abandons jobs or fails a workflow at startup with no job, which then shows nowhere on the pull request: rerun once, and before merging check each required context by name (`gh api .../required_status_checks` against `gh pr checks`).
- Dependabot: merge a green grouped PR; a security PR on a floor requirement file is merged only while the new version stays inside the floor the compatibility matrix declares, otherwise closed and its alert dismissed as test-only by the user.
- Actions cache (10 GB repository limit): pull requests only restore; pushes, the nightly and a manual run save. Check the split with `gh api repos/jubasse/seampact/actions/cache/usage` and the caches listing after a CI change.

## Paths

Handoff `.work/HANDOFF.md`; decisions `.work/decisions.md` (landed ones in `.work/archive/decisions-merged.md`); lane briefs `.work/plan/`; reports `.work/<lane>-report.md`; reviews `.favir/local/review/`; cost audit `.work/tools/audit.py <session-id>` and `.work/agent-cost-audit.md`, run at each wave end.

Python: the uv workspace is `python/` (lock `python/uv.lock`); every Python agent prompt sets `UV_PYTHON_INSTALL_BIN=0`, so uv links no `python` into `~/.local/bin`, and its worktree runs `uv sync --locked --all-packages` from `python/`. The consumers are `scripts/consumers/targets/fastapi/` and `drf/`; the workflows are `p7-python-core.yml`, `p7-fastapi.yml` and `p7-drf.yml`.
