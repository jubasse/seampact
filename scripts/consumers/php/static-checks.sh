#!/bin/sh
# Static checks of the PHP an assembled and installed consumer app generated: `static-checks.sh <app>`.
# `php -l` lints every generated file and PHPStan analyses it at level max, with no baseline and no ignore. The Laravel
# and Symfony apps also generate the reference contract under the options their own tree does not use
# (`golden-options.<target>.yaml`), with the task title made sensitive, and `reserved-word-contract`, whose route is a
# PHP reserved word, and check that tree too; it is removed when the checks pass. PHPStan is installed once in SEAMPACT_STATIC_TOOLS, `<app>/../static-tools` by default, so the
# variants of one work directory share it.
set -eu

if [ "$#" -ne 1 ]; then
  echo "usage: static-checks.sh <app>" >&2
  exit 1
fi

app=$(cd "$1" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
tools=${SEAMPACT_STATIC_TOOLS:-$app/../static-tools}
cd "$app"

# The launcher of `seampact/compiler`: in a Symfony app `vendor/bin/seampact` may be another one.
seampact=vendor/seampact/compiler/bin/seampact

# One line: the target, then the directory the app's tree is generated in.
layout_json=$("$seampact" layout)
layout=$(printf '%s' "$layout_json" | php -r '$layout = json_decode(stream_get_contents(STDIN), true, flags: JSON_THROW_ON_ERROR); echo $layout["entries"][0]["use"], " ", $layout["outDir"], "\n";')
target=${layout%% *}
generated=${layout#* }

case "$target" in
  laravel) config="$here/phpstan.neon" ;;
  symfony | api-platform) config="$here/phpstan-symfony.neon" ;;
  *) echo "static-checks.sh: no PHP static checks for the target '$target' of $app." >&2; exit 1 ;;
esac

golden_options="$here/golden-options.$target.yaml"
options_contract="$app/static-checks-contract"
reserved_word_contract="$app/static-checks-reserved-word"
options_config="$app/seampact.static-checks.config.yaml"
options_tree=""

if [ -f "$golden_options" ]; then
  # The out directory the config names, beside the app's own tree so that the app autoloads its namespace.
  options_tree="$app/$(sed -n 's/^outDir: //p' "$golden_options")"
  rm -rf "$options_tree" "$options_contract" "$reserved_word_contract"
  cp -R "$here/reserved-word-contract" "$reserved_word_contract"
  cp -R "$repo/fixtures/reference" "$options_contract"
  # `Task.title`, which `CreateTask` picks: a picked member takes no `sensitive` of its own.
  awk '$0 == "    title: { type: string, minLength: 1, maxLength: 200 }" { print "    title: { type: string, minLength: 1, maxLength: 200, sensitive: true }"; sensitive++; next }
    { print }
    END { exit sensitive != 1 }' "$repo/fixtures/reference/shared/schemas.yaml" > "$options_contract/shared/schemas.yaml" || {
    echo "static-checks.sh: fixtures/reference/shared/schemas.yaml has no single 'title' member to make sensitive; update static-checks.sh." >&2
    exit 1
  }
  cp "$golden_options" "$options_config"
  "$seampact" generate --config "$options_config"
fi

files=$(find "$generated" ${options_tree:+"$options_tree"} -name '*.php' | wc -l)
if [ "$files" -eq 0 ]; then
  echo "static-checks.sh: no PHP file under $generated; generate the app first." >&2
  exit 1
fi

find "$generated" ${options_tree:+"$options_tree"} -name '*.php' -print0 \
  | xargs -0 -n 1 -P 4 sh -c 'output=$(php -l "$0" 2>&1) || { echo "$output" >&2; exit 1; }'
echo "static-checks.sh: php -l passes on $files files."

# The version the target's package is analysed with.
phpstan_version=$(php -r '$manifest = json_decode(file_get_contents($argv[1]), true, flags: JSON_THROW_ON_ERROR); echo $manifest["require-dev"]["phpstan/phpstan"];' "$repo/php/$target/composer.json")
phpstan="$tools/vendor/bin/phpstan"
if ! { [ -x "$phpstan" ] && "$phpstan" --version | grep -qF "version $phpstan_version"; }; then
  mkdir -p "$tools"
  composer require --working-dir="$tools" --no-interaction --no-progress "phpstan/phpstan:$phpstan_version"
fi

"$phpstan" analyse --configuration "$config" --no-progress --memory-limit=2G "$generated" ${options_tree:+"$options_tree"}

if [ -n "$options_tree" ]; then
  rm -rf "$options_tree" "$options_contract" "$reserved_word_contract" "$options_config"
fi
