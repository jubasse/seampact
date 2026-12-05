The registry of every first-party generator of the build.

## Adding a target

A target's code lives in its own crates (`crates/gen-<id>`, or a module of its family library). Outside them, a target costs these four edits, and no other:

1. The root `Cargo.toml`, `[workspace.dependencies]`: one line per new crate.
2. `crates/generators/Cargo.toml`: one line per crate the registry names.
3. `crates/generators/src/lib.rs`: one `&STATIC` per target in `registry()`.
4. The compatibility data, for a target that has a record.

A PHP, Python or Java target costs the same four edits. Its language costs one more, once: its extension row in `crates/writer/src/finish_files.rs` (code-model.md section 2).

Nothing else changes. `xtask/src/deps.rs` reads the `family-*` and `gen-*` directories, and the workspace takes every `crates/*`. The unified refusal list is built from the registry: a registered target sets `refusal_codes.own` (`Some(&[])` when it has no literal code) and lists `seampact_plan::refusal_code::ALL` among its `shared` lists, or `tests/refusal_codes.rs` fails. `config.target.not-built` stops by itself once the registry has the id, which must be a `FIRST_PARTY_TARGETS` id.
