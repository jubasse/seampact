#!/bin/sh
# Pre-commit, four fast checks on the staged files so a slip never costs a CI round trip:
# 1. refuses added lines citing a lead decision id or a git-ignored working path;
# 2. formats the staged files with biome and stages the result;
# 3. lints them with biome (ESLint stays in CI);
# 4. refreshes the codebase map for the staged files when codebase-map is installed (a failure only warns).
# A file that also has unstaged changes is not formatted or linted: formatting and staging it
# would commit those changes too. CI's format and lint checks stay the guarantee.

set -u

# The map must see the formatted files, so this runs after the format step and before every clean exit.
refresh_codebase_map() {
  # A GUI git client or an IDE has a minimal PATH: fall back to the mise shim of the global install.
  codebase_map=$(command -v codebase-map 2>/dev/null || true)
  [ -x "$codebase_map" ] || codebase_map="${MISE_DATA_DIR:-$HOME/.local/share/mise}/shims/codebase-map"
  if [ -x "$codebase_map" ]; then
    "$codebase_map" refresh --index --out-dir .codebase-map ||
      echo "codebase-map: the maps were not refreshed (see above); run codebase-map refresh --all before pushing" >&2
  fi
}

# Files that name the lead's working files on purpose (AGENTS.md "Files").
leaked_reference_check=$(git -c core.quotepath=false diff --cached -U0 --diff-filter=ACMR -- . \
  ':(exclude).claude/agents' ':(exclude)AGENTS.md' ':(exclude)docs/agents/orchestrator.md' \
  ':(exclude).gitignore' ':(exclude)eslint.config.js' ':(exclude)scripts/hooks/pre-commit.sh' |
  awk '/^\+\+\+ / { path = substr($0, 7); next }
       /^\+/ && /LD-[0-9]+|\.work\// { print path ": " substr($0, 2) }')

if [ -n "$leaked_reference_check" ]; then
  echo "pre-commit: commit refused, committed text must not cite LD-<n> or point into .work/:" >&2
  printf '%s\n' "$leaked_reference_check" >&2
  exit 1
fi

unstaged_files=$(git -c core.quotepath=false diff --name-only)

fully_staged_files=$(git -c core.quotepath=false diff --cached --name-only --diff-filter=ACMR | while IFS= read -r staged_file; do
  if printf '%s\n' "$unstaged_files" | grep -qxF -- "$staged_file"; then
    echo "pre-commit: $staged_file has unstaged changes, not formatted (CI checks the format)" >&2
    continue
  fi

  printf '%s\n' "$staged_file"
done)

if [ -z "$fully_staged_files" ]; then
  refresh_codebase_map
  exit 0
fi

if ! pnpm exec biome --version >/dev/null 2>&1; then
  echo "pre-commit: biome is not installed in this checkout, files not formatted; run pnpm install --frozen-lockfile" >&2
  refresh_codebase_map
  exit 0
fi

# Biome skips the files it does not handle (Markdown, YAML, PHP, Python, ignored paths).
if ! printf '%s\n' "$fully_staged_files" | tr '\n' '\0' |
  xargs -0 pnpm exec biome format --write --no-errors-on-unmatched --files-ignore-unknown=true; then
  echo "pre-commit: commit refused, biome could not format the files above; fix the syntax error it printed" >&2
  exit 1
fi

printf '%s\n' "$fully_staged_files" | tr '\n' '\0' | xargs -0 git add --

if ! printf '%s\n' "$fully_staged_files" | tr '\n' '\0' |
  xargs -0 pnpm exec biome lint --no-errors-on-unmatched --files-ignore-unknown=true; then
  echo "pre-commit: commit refused, fix the biome lint errors printed above" >&2
  exit 1
fi

refresh_codebase_map
