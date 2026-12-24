#!/bin/sh
# Assembles the Laravel consumer in <work>: `assemble.sh <work> <bundled>
# [allow-listed|route-check-off|hook-check-off|pack-laravel|pack-jsonapi|laravel-spatie]` copies the app into <work>/app (or
# <work>/app-<variant> for a boot variant's app, built from `seampact.<variant>.config.yaml`, or <work>/app-pack-laravel,
# whose paged lists answer Laravel's paginators from `pack-laravel/app`, or <work>/app-pack-jsonapi, whose controllers in
# `pack-jsonapi/app` answer JSON:API resources over Eloquent models, or <work>/app-laravel-spatie, the default app
# with `seampact/laravel-spatie` and spatie/laravel-permission installed and the overlay of `../laravel-spatie`),
# points its path repositories at the repository's php/ packages, and points its contract at the bundle that
# `bundle.sh` wrote to <bundled> (for pack-laravel, the bundle of fixtures/golden/pack-laravel/contract; for
# pack-jsonapi, the bundle of pack-jsonapi/contract), committed into the local git repository <work>/contract-repo
# (<work>/contract-repo-pack-laravel, <work>/contract-repo-pack-jsonapi) with the tag v1.0.0. The
# `input-rules` case's contract, which a config lists as its `inputRules` source, is the bundle `bundle.sh` wrote to
# the `input-rules` directory beside <bundled>, committed the same way into <work>/contract-repo-input-rules. The app
# directory is new. `../../php/use-binary.php` then points the app at the `seampact` binary `SEAMPACT_BIN` names, the one
# its launcher runs.
set -eu
: "${SEAMPACT_BIN:?set it to the absolute path of the seampact binary the app generates with}"

work="$1"
bundled="$2"
variant="${3:-}"
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
suite_package=$(cd "$here/../../php/suite" && pwd)
contract_repo="$work/contract-repo"
input_rules_bundled="$(dirname "$bundled")/input-rules"
input_rules_repo="$work/contract-repo-input-rules"
input_rules_source='  inputRules: { path: input-rules-contract }'

case "$variant" in
  "") app="$work/app"; config="seampact.config.yaml" ;;
  allow-listed | route-check-off | hook-check-off) app="$work/app-$variant"; config="seampact.$variant.config.yaml" ;;
  pack-laravel) app="$work/app-pack-laravel"; config="seampact.config.yaml"; contract_repo="$work/contract-repo-pack-laravel" ;;
  pack-jsonapi) app="$work/app-pack-jsonapi"; config="seampact.config.yaml"; contract_repo="$work/contract-repo-pack-jsonapi" ;;
  laravel-spatie) app="$work/app-laravel-spatie"; config="seampact.config.yaml" ;;
  *) echo "usage: assemble.sh <work> <bundled> [allow-listed|route-check-off|hook-check-off|pack-laravel|pack-jsonapi|laravel-spatie]" >&2; exit 1 ;;
esac

if [ -e "$app" ]; then
  echo "assemble.sh: $app exists; give a new work directory." >&2
  exit 1
fi

if [ ! -d "$contract_repo" ]; then
  mkdir -p "$contract_repo"
  cp -R "$bundled/bundle" "$contract_repo/bundle"
  git -C "$contract_repo" init -q
  git -C "$contract_repo" add bundle
  git -C "$contract_repo" -c user.name=seampact -c user.email=seampact@localhost commit -qm "Bundle the reference contract."
  git -C "$contract_repo" tag v1.0.0
fi

if [ ! -d "$input_rules_repo" ]; then
  mkdir -p "$input_rules_repo"
  cp -R "$input_rules_bundled/bundle" "$input_rules_repo/bundle"
  git -C "$input_rules_repo" init -q
  git -C "$input_rules_repo" add bundle
  git -C "$input_rules_repo" -c user.name=seampact -c user.email=seampact@localhost commit -qm "Bundle the input-rules contract."
  git -C "$input_rules_repo" tag v1.0.0
fi

mkdir -p "$app"
cp -R "$here/app" "$here/bootstrap" "$here/config" "$here/public" "$here/routes" "$here/artisan" "$here/composer.json" "$app/"
cp "$here/$config" "$app/seampact.config.yaml"
case "$variant" in
  pack-laravel | pack-jsonapi) cp -R "$here/$variant/app" "$app/" ;;
esac
cp "$here/../spring-boot/credentials.json" "$app/credentials.json"
mkdir -p "$app/bootstrap/cache" "$app/storage/logs" "$app/storage/framework/cache" "$app/storage/framework/views"

sed -e "s#\"\.\./\.\./php/suite\"#\"$suite_package\"#" -e "s#\"\.\./\.\./\.\./\.\./php/#\"$repo/php/#" "$app/composer.json" > "$app/composer.json.new"
mv "$app/composer.json.new" "$app/composer.json"

# The adapter's overlay: its models, provider and migrations, the provider listed before the suite's, and the packages
# the adapter and spatie need, added by Composer so the manifest is not merged by hand.
if [ "$variant" = "laravel-spatie" ]; then
  overlay="$here/../laravel-spatie"
  cp -R "$overlay/app/." "$app/app/"
  cp -R "$overlay/database" "$app/"
  awk '$0 == "    App\\Providers\\SuiteServiceProvider::class," { print "    App\\Spatie\\SpatieAdapterServiceProvider::class," } { print }' "$app/bootstrap/providers.php" > "$app/bootstrap/providers.php.new"
  mv "$app/bootstrap/providers.php.new" "$app/bootstrap/providers.php"
  (
    cd "$app"
    composer config repositories.laravel-spatie --json "{\"type\":\"path\",\"url\":\"$repo/php/laravel-spatie\",\"options\":{\"symlink\":false,\"versions\":{\"seampact/laravel-spatie\":\"dev-develop\"}}}" --no-interaction
    composer require --no-update --no-interaction seampact/laravel-spatie:dev-develop spatie/laravel-permission:^8.0
  )
fi

php "$here/../../php/use-binary.php" "$app"

integrity=$(cat "$bundled/integrity")
"$here/../spring-boot/contract-source.sh" "$app" \
  "  contract:\n    git: { url: \"$contract_repo\", tag: v1.0.0, directory: bundle }\n    integrity: \"$integrity\""

# The case's contract is read from its bundle too, in the configs that serve its api.
if grep -qxF "$input_rules_source" "$app/seampact.config.yaml"; then
  input_rules_integrity=$(cat "$input_rules_bundled/integrity")
  input_rules_lines="  inputRules:\n    git: { url: \"$input_rules_repo\", tag: v1.0.0, directory: bundle }\n    integrity: \"$input_rules_integrity\""
  awk -v marker="$input_rules_source" -v lines="$input_rules_lines" '$0 == marker { print lines; next } { print }' "$app/seampact.config.yaml" > "$app/seampact.config.yaml.new"
  mv "$app/seampact.config.yaml.new" "$app/seampact.config.yaml"
fi
