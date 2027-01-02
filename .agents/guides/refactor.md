# Guide: refactor

Aim: a repository-wide move, rename, codemod or reformat done by a one-shot script, with nothing lost.

- The script is never committed; the brief says where it lives.
- Count first (files, occurrences) and print the count; change nothing the count did not predict.
- Dry run on a throwaway clone outside the repository. Fix the script, never the clone; remove the clone at the end.
- A name that is shadowed or also appears in strings needs a syntax-aware script.
- A target that changes a version, a pack or a fixture: run `cargo xtask oracle`.

## Before you hand back

- [ ] The script prints one summary line per step (counts, verdict).
- [ ] A lossless check passed: same test count, no dangling path, or a whitespace-only diff.
- [ ] `cargo fmt --all --check` if `.rs` files changed.
