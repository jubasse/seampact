# Guide: implement

Aim: the behaviour the brief asks for, proved by tests, in the smallest diff that reads well. Also for the fixes of a review.

## Keep in mind

- Work item by item: open the files of the current item, commit it green, then open the next ones.
- Before a helper, a script or a directory: `codebase-map query`, then `rg` the target directory; reuse or extend what exists.
- A bug fix starts with a test that fails for the reported reason. Other tests follow A47: unit tests on stable bricks, the end-to-end slice otherwise.
- The code map reads a header in every new source or script directory: a `//` comment at the top of its `index.ts` whose first sentence says what the directory holds, or a one-line `README.md`.
- Never edit `docs/conformance/checklist.yaml`; entries in `docs/conformance/proofs/` wait for the testing phase (A47).
- Rust: clippy of the touched crate at the first compile, not at the end.
- Fixes of a review: answer each item with "fixed in <sha>" or why not, and look for the same defect elsewhere in the diff.

## Often missed

- Input dropped or defaulted without a word: use it, refuse it with a diagnostic, or list it as out of scope.
- A refused form you open: generate every reference API of `fixtures/golden/reference` with the target and list what each refuses. A setting accepted and not written is a defect.
- Names that hide leaks: one odd name (`x/y`, `a~b`) and one place below a map in a test contract.
- A changed version, pack or fixture: run `cargo xtask oracle`. After a bless, the tests of every crate that reads the blessed files.
- After a rebase: the tests of what came in, not only yours.
- Rule ids, messages and fixes consistent across code, tests and docs.

## Before you hand back

Put the evidence in the report.

- [ ] You read your whole diff as a reviewer would, and fixed what you found.
- [ ] `git diff --stat <base>...HEAD` lists only files you own; `<base>` is the base branch the brief names.
- [ ] The local gate of AGENTS.md "Gates" passed on the last commit, on the packages you touched and those that import them; `cargo fmt --all --check` if a `.rs` file changed.
- [ ] `codebase-map refresh --check` passes (after a rebase or a map conflict: `codebase-map refresh --all`, then commit `.codebase-map`).
- [ ] The changeset holds one user-facing sentence, when users see the change.
- [ ] The tree is clean, and no known failure is left unsaid.
