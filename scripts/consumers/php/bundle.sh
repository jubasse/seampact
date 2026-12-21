#!/bin/sh
# Bundles the reference contract with the compiler binary (ADR 0011, The bundle), so the PHP jobs need no Node:
# `bundle.sh <binary> <out> [<contract> [<pack>]]` writes the bundle to <out>/bundle and its integrity pin to
# <out>/integrity; <out> is new. <contract> is a contract directory of the repository, `fixtures/reference` by default.
# <pack> is a first-party pack of `packages/packs` that the copied contract finds as `@seampact/<pack>`.
set -eu

# Absolute, since the binary runs from the sources directory.
binary="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
out="$2"
contract="${3:-fixtures/reference}"
pack="${4:-}"
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
sources="$out/sources"

if [ -e "$out" ]; then
  echo "bundle.sh: $out exists; give a new directory." >&2
  exit 1
fi
mkdir -p "$sources"
cp -R "$repo/$contract" "$sources/contract"
if [ -n "$pack" ]; then
  mkdir -p "$sources/contract/node_modules/@seampact"
  cp -R "$repo/packages/packs/$pack" "$sources/contract/node_modules/@seampact/$pack"
fi
printf 'openapi: none\nsources:\n  contract: { path: contract }\n' > "$sources/seampact.config.yaml"

integrity=$(cd "$sources" && "$binary" bundle --out "$out/bundle" --name @seampact/reference --version 1.0.0 | sed -n 's/^integrity: //p')
if [ -z "$integrity" ]; then
  echo "bundle.sh: the binary printed no integrity." >&2
  exit 1
fi

printf '%s\n' "$integrity" > "$out/integrity"
