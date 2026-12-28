The oracle harness of the Rust port: reads fixtures/expected/, compares a compiler subject's outputs with it exactly, and gives the verdict of `cargo xtask oracle`. A run gives each fixture a time limit (120 s by default, `--time-limit <seconds>` changes it): a fixture past it is named and fails the run.

## Writing the expected files

- `cargo xtask oracle --bless [<glob>] [--tool <name>]` makes what the run produces the expected files, then says how many it added, changed, removed and left as they were, and how many fixtures and halves `scripts/oracle/excluded.json` leaves as they were. It compares nothing: review the diff before you commit it.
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
