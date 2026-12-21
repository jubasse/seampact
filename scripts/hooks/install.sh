#!/bin/sh
# Points git at the versioned hooks in scripts/hooks, for this clone and its worktrees. Run by `pnpm install`.
if ! git rev-parse --git-dir >/dev/null 2>&1; then
  echo "install-hooks: not a git checkout, git hooks not installed"
  exit 0
fi
git config core.hooksPath scripts/hooks
