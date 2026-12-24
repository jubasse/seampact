#!/bin/sh
# Builds a wheel of every uv workspace member of `python/` into <out-dir> (ADR 0011 "Unpublished installs for test
# consumers"). The members come from `python/pyproject.toml`. The `seampact-compiler` wheel, which holds the binary of
# the `seampact` command, is built from the binary SEAMPACT_BIN names; without it that one wheel is left out, so a
# `[generate]` install from <out-dir> is refused. A release builds it from its signed assets (`p3-binary.yml`).
# Generated code refuses a runtime of another version and the checkout's runtime holds the version of its last release,
# so with SEAMPACT_BIN the `seampact-codegen` wheel is built from a copy of the workspace stamped with the binary's.
# Run it from anywhere; a failed build fails the script.
set -eu

if [ "$#" -ne 1 ]; then
  echo "usage: build-wheels.sh <out-dir>" >&2
  exit 2
fi

here=$(cd "$(dirname "$0")" && pwd)
. "$here/absolute-path.sh"
workspace=$(cd "$here/../../../python" && pwd)
excluded="seampact-compiler"
runtime="seampact-codegen"
runtime_version_file="codegen/src/seampact/codegen/runtime/version.py"

packages=$(python3 -I - "$workspace" "$excluded" <<'PY'
import sys
import tomllib
from pathlib import Path

workspace = Path(sys.argv[1])
excluded = sys.argv[2]
members = tomllib.loads((workspace / "pyproject.toml").read_text())["tool"]["uv"]["workspace"]["members"]

for member in members:
    name = tomllib.loads((workspace / member / "pyproject.toml").read_text())["project"]["name"]
    if name != excluded:
        print(name)
PY
)

mkdir -p "$1"
out=$(cd "$1" && pwd)

build_wheel() {
  uv build --wheel --package "$1" --out-dir "$out"
}

build_stamped_runtime_wheel() (
  version=$("$binary" --version)

  copy=$(mktemp -d)
  trap 'rm -rf "$copy"' EXIT
  tar -C "$workspace" --exclude=.venv -cf - . | tar -C "$copy" -xf -

  python3 -I - "$copy/$runtime_version_file" "$version" <<'PY'
import re
import sys
from pathlib import Path

version_file = Path(sys.argv[1])
version = sys.argv[2]

if not version:
    sys.exit("build-wheels.sh: `seampact --version` prints no version.")

constant = re.compile(r'^(RUNTIME_VERSION: Final = ")[^"]*(")$', re.MULTILINE)
stamped, count = constant.subn(lambda found: found[1] + version + found[2], version_file.read_text())

if count != 1:
    sys.exit(f"build-wheels.sh: {count} RUNTIME_VERSION constants in {version_file}, not the one to stamp.")

version_file.write_text(stamped)
PY

  cd "$copy"
  build_wheel "$runtime"
)

# The compiler wheel holds the binary as the release asset of its platform, listed in a SHA256SUMS beside it.
build_compiler_wheel() (
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) asset=seampact-linux-x64 ;;
    Linux-aarch64) asset=seampact-linux-arm64 ;;
    Darwin-x86_64) asset=seampact-darwin-x64 ;;
    Darwin-arm64) asset=seampact-darwin-arm64 ;;
    *) echo "build-wheels.sh: no release asset for $(uname -s) $(uname -m)." >&2; exit 1 ;;
  esac

  assets=$(mktemp -d)
  trap 'rm -rf "$assets"' EXIT
  cp "$binary" "$assets/$asset"
  (cd "$assets" && sha256sum "$asset" > SHA256SUMS)

  SEAMPACT_COMPILER_ASSETS="$assets" SEAMPACT_COMPILER_ASSET="$asset" build_wheel "$excluded"
)

if [ -n "${SEAMPACT_BIN:-}" ]; then
  binary=$(absolute_path "$SEAMPACT_BIN")
fi

cd "$workspace"
for package in $packages; do
  if [ "$package" = "$runtime" ] && [ -n "${SEAMPACT_BIN:-}" ]; then
    build_stamped_runtime_wheel
  else
    build_wheel "$package"
  fi
done

if [ -n "${SEAMPACT_BIN:-}" ]; then
  build_compiler_wheel
else
  echo "build-wheels.sh: SEAMPACT_BIN is not set, so no $excluded wheel was built." >&2
fi
