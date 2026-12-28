#!/bin/sh
# Static checks of the Python an assembled consumer app generated: `static-checks.sh <app>`.
# `ruff check`, `ruff format --check`, `mypy --strict` with the Pydantic plugin and pyright strict check every generated
# file with the config of `python/pyproject.toml` and the tools and stubs of the locked `python/` workspace, which is
# synced when it has no environment yet (an existing one is used as it is, so a floor row's pins stay). The app also
# generates the reference contract under `golden-options.yaml` and checks that tree too; it is removed when the checks
# pass. That config is a project of its own inside the app: beside the app's config it would remove the app's OpenAPI
# documents, which its `openapi: none` plans none of. The `seampact` command is SEAMPACT_BIN, or the one on the PATH.
set -eu

if [ "$#" -ne 1 ]; then
  echo "usage: static-checks.sh <app>" >&2
  exit 1
fi

app=$(cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
workspace="$repo/python"
tools="$workspace/.venv/bin"
. "$here/absolute-path.sh"

seampact=seampact
if [ -n "${SEAMPACT_BIN:-}" ]; then
  seampact=$(absolute_path "$SEAMPACT_BIN")
fi
if ! command -v "$seampact" > /dev/null; then
  echo "static-checks.sh: no '$seampact' command; set SEAMPACT_BIN or put the app's environment on the PATH." >&2
  exit 1
fi

cd "$app"

# One line: the target, then the directory the app's tree is generated in.
layout_json=$("$seampact" layout)
layout=$(printf '%s' "$layout_json" | python3 -I -c 'import json, sys
layout = json.load(sys.stdin)
print(layout["entries"][0]["use"], layout["outDir"])')
target=${layout%% *}
generated=${layout#* }

case "$target" in
  fastapi | drf | ninja) ;;
  *) echo "static-checks.sh: no Python static checks for the target '$target' of $app." >&2; exit 1 ;;
esac

if [ -z "$(find "$generated" -name '*.py' 2> /dev/null)" ]; then
  echo "static-checks.sh: no Python file under $generated; generate the app first." >&2
  exit 1
fi

options_project="$app/static_checks_project"
options_contract="$options_project/static-checks-contract"
options_config="$options_project/seampact.config.yaml"
options_tree="$options_project/static_checks_generated"
rm -rf "$options_project"
mkdir -p "$options_project"
cp -R "$repo/fixtures/reference" "$options_contract"

# Members `data`, `errors` and `fields` on the body of `createTask`, which picks them from `Task`.
awk '{ print } $0 == "    title: { type: string, minLength: 1, maxLength: 200 }" {
    split("data errors fields", names, " ")
    for (i = 1; i <= 3; i++) print "    " names[i] ": { type: string, minLength: 1, maxLength: 200 }"
    added++
  }
  END { exit added != 1 }' "$repo/fixtures/reference/shared/schemas.yaml" > "$options_contract/shared/schemas.yaml" || {
  echo "static-checks.sh: fixtures/reference/shared/schemas.yaml has no single 'title' member; update static-checks.sh." >&2
  exit 1
}
awk '$0 == "  pick: { from: Task, fields: [title, effort] }" {
    print "  pick: { from: Task, fields: [title, effort, data, errors, fields] }"; picked++; next
  }
  { print }
  END { exit picked != 1 }' "$repo/fixtures/reference/tasks/schemas.yaml" > "$options_contract/tasks/schemas.yaml" || {
  echo "static-checks.sh: fixtures/reference/tasks/schemas.yaml has no single 'CreateTask' pick; update static-checks.sh." >&2
  exit 1
}

sed "s/APP_TARGET/$target/" "$here/golden-options.yaml" > "$options_config"
"$seampact" generate --config "$options_config"

if [ ! -x "$tools/mypy" ]; then
  (cd "$workspace" && UV_PYTHON_INSTALL_BIN=0 uv sync --locked --all-packages)
fi

# Files are named one by one: a directory would let a tool skip some by its exclude rules.
python_files() {
  find "$1" "$2" -name '*.py' -print0
}

file_count=$(python_files "$generated" "$options_tree" | tr -cd '\0' | wc -c)

# Every tool runs, whatever the others found, so one run names all the findings.
failed=""

cd "$workspace"
python_files "$generated" "$options_tree" | xargs -0 "$tools/ruff" check --no-cache --config pyproject.toml ||
  failed="$failed 'ruff check'"
python_files "$generated" "$options_tree" | xargs -0 "$tools/ruff" format --no-cache --config pyproject.toml --check ||
  failed="$failed 'ruff format'"

# mypy names a module after its path from the current directory, so it runs in the app.
cd "$app"
python_files "${generated#"$app"/}" "${options_tree#"$app"/}" |
  xargs -0 "$tools/mypy" --config-file "$workspace/pyproject.toml" --cache-dir "$app/../.mypy-cache" ||
  failed="$failed mypy"

cd "$workspace"
python_files "$generated" "$options_tree" |
  xargs -0 "$tools/pyright" --project pyproject.toml --pythonpath "$tools/python" ||
  failed="$failed pyright"

if [ -n "$failed" ]; then
  echo "static-checks.sh: failed on $file_count files:$failed." >&2
  exit 1
fi
echo "static-checks.sh: ruff check, ruff format, mypy and pyright pass on $file_count files."

rm -rf "$options_project"
