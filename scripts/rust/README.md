The trace check of the Rust port: every function of the TypeScript files a crate ports has a line in its `trace.tsv`.

`pass-coverage.ts` writes the per-function coverage tables of the pass halves and the stages before them (`docs/maintainers/rust-design/passes/*.tsv`): which fixtures reach each TypeScript function, cut into port briefs. Run it as its header says, after the expected files change.

`member-rows-rust.ts` writes `crates/diff-table/src/ir_definition.rs` and `member_rows_data.rs` from the diff table of `packages/core/diff`; its header gives the command.

`native-functions.ts` lists the functions of PHP, Python and Kotlin files (`native-php.ts`, `native-python.ts`, `native-kotlin.ts`, over `native-source-mask.ts` and `native-brace-scan.ts`) so a native `trace.tsv` line `<rust path>#<fn>\t<file>#<function>` is checked like a TypeScript one.
