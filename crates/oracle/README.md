The oracle harness of the Rust port: reads fixtures/expected/, compares a compiler subject's outputs with it exactly, and gives the verdict of `cargo xtask oracle`. A run gives each fixture a time limit (120 s by default, `--time-limit <seconds>` changes it): a fixture past it is named and fails the run.

## Writing the expected files

- `cargo xtask oracle --bless [<glob>] [--tool <name>]` makes what the run produces the expected files, then says how many it added, changed, removed and left as they were, and how many fixtures and halves `crates/oracle/excluded.json` leaves as they were. It compares nothing: review the diff before you commit it.
- It refuses to start over uncommitted changes under `fixtures/expected/`, and writes nothing unless every selected case produces its outputs.
- It runs again until a run changes nothing, because a tool reads expected files the same bless writes: at most the number of pass halves plus 3 runs. A run that does not pass, one that leaves the files as an earlier one did (a loop), or a last one that still changes a file, puts every file back.
- A one-command case that records no call says so in `recorded-calls.json` (`[]`) of its expected directory, which the bless writes; a command case with neither calls nor this file fails the comparison, as does one whose calls do not cover its commands one for one.
- A bless of a fixture whose pack is not installed fails and names `pnpm install`.
- The pass half deltas and the schema calls come from a compile the subject records, never from the files already there, so those of an api renamed or gone are removed. The recorded CLI calls cannot be planned that way: a command case never blessed and holding none fails the bless, and you commit its calls, or `{}` as its transcript under `cli/` when it records none.
- A blessed file holds `<root>` for the run root and `<version>` for the version of this workspace where the build writes it. `rule-coverage.json` is written by an unglobbed run only; a globbed bless that changes the observed rule ids says so.

## Reading a run

- `cargo xtask oracle [<glob>] [--half <name>]`: the glob, quoted, selects fixture paths relative to `fixtures/`; `--half tree.nodes` compares that pass half's delta and diagnostics alone.
- The first line counts fixtures, compared, match, differ; `service calls` and `rule ids` lines follow when the run checks them; each `oracle:` line is a problem that fails the run (an internal error, an expected file no fixture produces).
- A whole comparison also fails when `rule-coverage.json` differs from the rule ids observed, on a planned pass half or schema call that has no expected file or differs from it, on a half or schema call file nobody plans, and on an expected directory no fixture owns.
- Only the first failing mismatch prints: its fixture, file, JSON pointer, a summary, then the expected and actual lines around it.
- A file differs as soon as its text is not the one `--bless` would write: the run root and the version of the workspace are the only parts written as tokens (`<root>`, `<version>`). An archive compares by its listing, a written file that is no text by its hash.
- Mismatch kinds: `Value`, `Added`, `Removed`, `MemberOrder`, `Text` (layout, escapes, number notation: the values read equal) and `Unparsable`.

## Case formats

A glob matches fixture paths: `**` any path, `*` one segment, a path without glob characters also matches what is below it.

### Fixtures and expected files

A fixture is a directory under `fixtures/` holding `workspace.yaml` or `api.yaml` (`fixtures/expected/` is left out), sorted by UTF-16 code units. `crates/oracle/excluded.json` lists the fixtures the oracle cannot compile alone (`fixtures`) and those whose halves it does not write (`halves`), each with a one-line reason.

Per fixture, under `fixtures/expected/<fixture path>/`:

- `diagnostics.json`: `{ "workspace": [...], "apis": [{ "api", "diagnostics": [...] }] }`, in the order the compiler returns them;
- `ir/<api>.json` and `source-map/<api>.json`: the bytes the IR writer emits (those of `seampact compile --out`);
- `halves/<api>/<NN>-<half>.json`: what each pass half wrote, in run order (`NN` is the position in `pipelineHalves`; a half that did not run has no file), `operations` keyed by operation id, every other list by index;
- `halves/<api>/<NN>-<half>.diagnostics.json`: the diagnostics that half reported, sorted as `diagnostics.json` is; written only when the half reported at least one, so an absent file next to a delta means `[]`;
- `schema-calls/<api>.json`: `[{ "method", "args": [...], "answer"? }]`, the calls the halves after `tree.schemas` made to the schema service (`typeUse`, `checkExample`, `queryWire`, `checkTextExample`), deduplicated by method and arguments in the order of the first call; `answer` is absent when the service answered `undefined`; written only when the api has at least one call, so an absent file means no call. One question never has two answers: the writer throws if it does. Four `checkTextExample` calls are recorded, all from converted fixtures.

`fixtures/converted/<half>/<test file stem>/<case>/` holds fixtures converted from the unit tests of the pass halves: one fixture per distinct contract that a test compiled and whose half delta or diagnostics are not empty, with the whole expected tree like every other fixture. They are compiled and compared as any fixture.

### Tool outputs

Beside the compiler, the oracle holds the expected outputs of the tools of layer 3.2 (`docs/maintainers/rust-design/cli-and-tools.md`, section 4). A glob matches a case path as it matches a fixture path. A unit directory sits next to a case's own expected entries under `fixtures/expected/<case path>/`, so a fixture never nests below a directory named `openapi`, `openapi-merge`, `lint`, `diff`, `bundle`, `cli`, `cli-config`, `editor-schemas` or `bundle-fetch`.

#### Cases

| Unit | Case | Expected, under `fixtures/expected/<case path>/` |
|---|---|---|
| `openapi` | every fixture api with an IR, default options (a fixture holding `openapi.options.json` uses it for all its apis); a converted case `fixtures/converted/openapi/<test stem>/<case>/` holding `ir.json` (the IR the test emitted) and an optional `openapi.options.json`; the api is `ir.json`'s `api.name` | `openapi/<api>/<document>.yaml`, or `openapi/<api>.refusals.json` |
| `openapi-merge` | `fixtures/openapi-merge/<case>/merge.json` | `openapi-merge/merged.yaml` or `openapi-merge/refusals.json` |
| `lint` | every fixture api that compiles | `lint/<api>.json`, only when non-empty |
| `diff-table` | none, one global case | `fixtures/expected/diff-table.json` |
| `diff` | `fixtures/diff/<case>/` and `fixtures/converted/diff/<test stem>/<case>/`: `before/`, `after/` (each a fixture, or a single `before.ir.json` / `after.ir.json` for an api a test built as an IR) and an optional `diff.options.json` | `diff/result.json`, `diff/report.txt` |
| `bundle` | `fixtures/bundle/<case>/`: `bundle.json`, and the workspace beside it or named by `workspace` (a path relative to the case, outside it too) | `bundle/files.json`, `bundle/manifest.json`, `bundle/integrity.txt`, `bundle/ustar.json`, or `bundle/refusals.json` |
| `cli` | `fixtures/cli/<case>/` and `fixtures/converted/cli/<test stem>/<case>/`: `cli.json` and `tree/` (the project); discovery stops below a `cli.json` | `cli/transcript.json` |
| `cli-config`, `editor-schemas`, `bundle-fetch` | the calls a CLI case makes, recorded while the command runs | `<unit>/<NN>-<function>.json` under the CLI case |

Case files:

- `openapi.options.json`: the raw emitter options `{ "extensions"?, "reasons"?, "inputSchemas"?, "servers"? }`; absent means the defaults. A raw value the emitter option parser refuses is a case: the expected file is the refusals.
- `merge.json`: `{ "name": string, "prefix": { "<api>": string }, "emitter"?: <raw emitter options>, "inputs": [{ "fixture": "<fixture path under fixtures/>", "api": string, "document"?: string, "operations"?: [string] }] }`. An input's IR is the expected `ir/<api>.json` of that fixture, kept to the listed operation ids when `operations` is present. `emitter` goes through the same parser as `openapi.options.json`; a refusal there is the case's refusals.
- `diff.options.json`: `{ "today": "YYYY-MM-DD", "gate"?, "exempt"? }` with those member names; absent means `{ "today": "2026-01-01" }`.
- `bundle.json`: `{ "workspace"?: "<workspace file relative to the case>", "name"?: string, "version"?: string }`; `workspace.yaml` (else `api.yaml`) of the case by default; the reader root is the directory of that file; an absent name or version comes from the case's `package.json`.
- `cli.json`: `{ "argv": [string], "cwd"?: "<directory relative to tree/>", "env"?: { "SEAMPACT_CACHE_DIR"?: "<directory relative to the run root>", "SEAMPACT_ALLOW_LOCAL"?: string } }`. Any other variable name is refused. Absent, `SEAMPACT_CACHE_DIR` is `<root>/.cache`. The command runs with `today` fixed to `2026-01-01`. The second form, `steps`, is below ("Generate and check cases").
- `git-source/<tag>/` beside `tree/`: the harness builds `<root>/git-source.git`, a bare repository whose commits, in name order, each hold exactly one directory as their tree and are tagged with its name; the repository sits beside `tree/`'s content in the root, so a config in a subdirectory names it `../git-source.git` and runs with that `cwd`; the case's config names it `../git-source.git`. Needs `git` on the PATH.

`<root>` is a fresh copy of `tree/` (and `git-source.git`) in a temporary directory; it is written `<root>` in every expected text.

#### Expected files

- `openapi/<api>/<document>.yaml`, `openapi-merge/merged.yaml`: the YAML text; `<document>` is the `api.documents` key, `default` for the one document of an api that declares none.
- `*refusals.json` (OpenAPI, merge): `[{ "code", "message", "fix", "operation"?, "member"?, "docs"? }]`, in emit order. `bundle/refusals.json`: the list of bundle failures.
- `lint/<api>.json`: the diagnostics the linter gives (no plugins), each as one entry of `diagnostics.json`, in its order. `declared` and `locations` come from compiling the fixture.
- `diff-table.json`: `{ "codes": [...], "table": [...] }`, the diff codes and table.
- `diff/result.json`: the diff result when `before/` and `after/` each compile to one api, else `{ "<api>": <result> }` in api-name order. `diff/report.txt`: the text report, for several apis each report preceded by a line `== <api> ==` and a blank line between reports. An api of the sides with no IR makes the case a write error.
- `bundle/files.json`: `[{ "path", "size", "sha256" }]`, the manifest's `files`; `bundle/manifest.json`: the manifest's bytes; `bundle/integrity.txt`: the integrity and a newline; `bundle/ustar.json`: `[{ "path", "size", "mode", "uid", "gid", "mtime", "type", "uname", "gname", "sha256" }]`, one per tar entry in archive order, `size` and `sha256` left out for `seampact-bundle.json`.
- `<unit>/<NN>-<function>.json`: `{ "function", "args": [...], "result", "written"? }`. `NN` is the call's position among that unit's calls in the case, from `01`, in call order (a call nested in another counts from where it starts). Recorded: `cli-config` `readAppConfig`, `readRootConfig`, `readWorkspaceConfigs`, `readRunConfig`; `editor-schemas` `editorDeclarations`, `writeEditorSchemas`; `bundle-fetch` `fetchBundle`, `compileWorkspaceWithImports`; and, as `cli-config` calls, `selectArtefacts`, `planAppDocuments` and `planMergedDocuments`. `args` and `result` are what `JSON.stringify` writes with a `Map` as an object and a `Set` as an array, both in insertion order; the `reader` of `compileWorkspaceWithImports` becomes `{ "root": <the call's fetch.baseDirectory> }`. `written` holds the files the call created or changed (`{ "<path>": { "sha256", "text"? } }`, relative to the run root); the Rust subject replays each call on the case's tree as it was before the command. `generate` and `check` run the same `compileWorkspaceWithImports` and `writeEditorSchemas` calls as `compile`, which the compile cases record, so their `bundle-fetch` and `editor-schemas` calls are not recorded; `init` records neither `cli-config` nor `bundle-fetch`. In a `steps` case the entry also holds `"step"`, the position of the `argv` step the call ran in, and the subject replays it on its own tree as it was before that step.
- `cli/transcript.json`: `{ "exit", "stdout", "stderr", "written": { "<path>": { "sha256", "text"? } }, "removed": [string] }`, paths relative to the run root, `text` present for UTF-8 files, `ustar` (the `bundle/ustar.json` entries of the gunzipped archive) present for a `.tgz`, whose `sha256` is not compared because its gzip bytes change once; `written` sorted by path.

Converted cases were recorded from the unit tests of the 1.x OpenAPI and diff tools, one case per distinct input; they are committed and nothing records them again. The merge, lint, bundle and CLI cases are written by hand from fixtures.

### Generate and check cases

A CLI case whose `cli.json` holds `steps` instead of `argv` runs several commands on one root, in order (cases of `generate` and `check`, whose second command needs the files the first wrote).

- `cli.json`: `{ "steps": [<step>, ...], "env"? }`, `env` as above for every step. A step is one of: `{ "argv": [string], "cwd"? }` (a command, as the first form), `{ "write": { "<path>": "<text>" } }` (writes each file under the root, creating directories), `{ "remove": ["<path>"] }` (deletes each file or directory under the root; a path that is absent is a case error). Paths are relative to the root and `/` separated; a `write` or `remove` step has no transcript. A case holds `argv` or `steps`, never both; at least one `argv` step.
- `cli/<NN>-transcript.json` per `argv` step, in the shape of `cli/transcript.json`; `NN` is the step's position among the `argv` steps, from `01`. A `steps` case writes no `cli/transcript.json`. `written` and `removed` compare the root just before the step with the root just after it, so a `write` or `remove` step is never in a transcript.
- A check reads only the files the `generate` step of its own run wrote.
- `use: probe-server`, `probe-provider` and `probe-client` resolve to the generators of `crates/gen-probe`, which the oracle adds to the registry of its build. Their options, and the `request.json` they write with `echo: true`, are in `docs/maintainers/rust-design/generators.md`, section 2.

### Family cases

`fixtures/cli/family-<id>-<variant>/` are `steps` cases (`generate`, then `check`) that run one first-party TypeScript target:

- One case per target and `tasks*` api of `fixtures/reference` (`family-<id>-<api directory>`), one per non-default value of each enumerated option (`family-<id>-<option>-<value>`, on the `tasks` api), and one per contract a target refuses forms of (`family-<id>-golden-<name>`).
- The target's providers are linked as a real app links them: servers read the `ts` types and the `zod` validators, fronts the `fetch` client over the `ts` types.
- The config names the short id of the target; the tree holds a stub `package.json` of each framework and library the compatibility check reads.
- A `config.target.not-built` answer counts as not ported: skipped, never a match.

### Native cases

`fixtures/cli/native-<id>-<variant>/` are `steps` cases (`generate`, then `check`) that run one first-party native target (`laravel`, `symfony`, `api-platform`, `fastapi`, `drf`, `ninja`, `spring-boot`):

- One case per target and `tasks*` api of `fixtures/reference` (`native-<id>-<api directory>`), and one per non-default value of each enumerated option (`native-<id>-<option>-<value>`, on the `tasks` api). One entry `api` (`out: Api` for PHP, `out: api` for Python, the entry id for Spring Boot), `openapi: none`; PHP cases hold a `composer.json` with the PSR-4 namespace the generated classes take. The tree holds no framework stubs.
- Both commands must exit 0. The files `generate` writes are compared with the tree in `fixtures/expected/native/<id>/<variant>/` (paths relative to the project root, the manifest included), and the transcripts with `cli/<NN>-transcript.json`, which hold no written file. No call is recorded.
- A `config.target.not-built` answer counts as not ported, as for family cases.

### Rules without a fixture

`fixtures/expected/rule-coverage.json` (`{ "<rule id>": ["<fixture path>", ...] }`) lists with `[]` five rule ids that no contract fixture can trigger:

- `derive/error-params`: declared in the rule type, reported nowhere.
- `finalize/id-collision`: `tree/name-collision` refuses the same collisions earlier.
- `tree/relay-unknown`: needs an imported IR from a newer seampact with unknown closed values, which a contract cannot write.
- `load/expansion-limit`, `load/file-too-large`: size budgets too large for a committed fixture; unit tests cover them.

The diagnostics cap is silent: past it, diagnostics are dropped with no marker, so `diagnostics-cap-at` and `diagnostics-cap-over` expect the same output.
