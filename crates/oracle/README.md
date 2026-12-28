The oracle harness of the Rust port: reads fixtures/expected/, compares a compiler subject's outputs with it under differences.yaml, and gives the verdict of `cargo xtask oracle`. A run gives each fixture a time limit (120 s by default, `--time-limit <seconds>` changes it): a fixture past it is named and fails the run.

## Writing the expected files

- `cargo xtask oracle --bless [<glob>] [--tool <name>]` makes what the run produces the expected files, then says how many it added, changed, removed and left as they were, and how many fixtures and halves `scripts/oracle/excluded.json` leaves as they were. It compares nothing: review the diff before you commit it.
- It refuses to start over uncommitted changes under `fixtures/expected/`, and writes nothing unless every selected case produces its outputs.
- It runs again until a run changes nothing, because a tool reads expected files the same bless writes: at most the number of pass halves plus 3 runs. A run that does not pass, one that leaves the files as an earlier one did (a loop), or a last one that still changes a file, puts every file back.
- The pass half deltas and the schema calls come from a compile the subject records, never from the files already there, so those of an api renamed or gone are removed. The recorded CLI calls cannot be planned that way: a command case never blessed and holding none fails the bless, and you commit its calls, or `{}` as its transcript under `cli/` when it records none.
- A blessed file holds `<root>` for the run root and `<version>` for the version of this workspace where the build writes it. `rule-coverage.json` is written by an unglobbed run only.

## Reading a run

- `cargo xtask oracle [<glob>] [--half <name>]`: the glob, quoted, selects fixture paths relative to `fixtures/`; `--half tree.nodes` compares that pass half's delta and diagnostics alone.
- The first line counts fixtures, compared, match, differ; `service calls` and `rule ids` lines follow when the run checks them; each `oracle:` line is a problem that fails the run (an internal error, a stale difference, an expected file no fixture produces).
- Only the first failing mismatch prints: its fixture, file, JSON pointer, a summary, then the expected and actual lines around it.
- Mismatch kinds: `Value`, `Added`, `Removed` (an entry can accept them), `MemberOrder`, `Text` (layout, escapes, number notation) and `Unparsable` (no entry accepts them).
- A `differences.yaml` entry matches by fixture globs, output, optional api, half and JSON pointer (`*` for one segment) or generated path, plus its `change` kind and optional `from` and `to` values; an entry that matches nothing fails the run as stale.
- A new entry comes with a test in `crates/oracle/tests/oracle_run.rs` showing the committed differences accept it.
