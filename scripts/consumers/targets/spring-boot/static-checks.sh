#!/bin/sh
# Static checks of the Java an assembled Gradle consumer app generated: `static-checks.sh <app> [gradle arguments]`,
# after `./gradlew seampactGenerate`. javac, with every lint on and no warning allowed (`lintGeneratedSources`),
# compiles every generated file, and the app's `GeneratedRedactionTest` checks that the generated records hide their
# secrets. The app also generates the reference contract under `golden-options.yaml` and compiles that tree too; it is
# removed when the checks pass. The app's own tree is read as it is on disk and never regenerated. The compiler is
# SEAMPACT_BIN.
set -eu

if [ "$#" -lt 1 ]; then
  echo "usage: static-checks.sh <app> [gradle arguments]" >&2
  exit 1
fi

app=$(cd "$1" && pwd)
shift
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../../.." && pwd)
. "$repo/scripts/consumers/python/absolute-path.sh"

if [ ! -x "$app/gradlew" ]; then
  echo "static-checks.sh: $app has no gradlew; assemble the app with the Gradle build (assemble.sh <dir> [variant] gradle)." >&2
  exit 1
fi
if [ -z "${SEAMPACT_BIN:-}" ]; then
  echo "static-checks.sh: set SEAMPACT_BIN to the seampact binary." >&2
  exit 1
fi
seampact=$(absolute_path "$SEAMPACT_BIN")
version=$("$seampact" --version)
cd "$app"

app_tree=build/generated/sources/seampact/main
redaction_test=src/test/java/com/example/consumer/GeneratedRedactionTest.java

if [ -z "$(find "$app_tree" -name '*.java' 2> /dev/null)" ]; then
  echo "static-checks.sh: no Java file under $app/$app_tree; run ./gradlew seampactGenerate in the app first." >&2
  exit 1
fi

options_contract=static-checks-contract
options_config=seampact.static-checks.config.yaml
options_tree=build/static-checks/generated
rm -rf "$options_contract" build/static-checks
cp -R "$repo/fixtures/reference" "$options_contract"
cp "$here/golden-options.yaml" "$options_config"
"$seampact" generate --config "$options_config"

file_count=$(find "$app_tree" "$options_tree" -name '*.java' | wc -l)

# The app's build, on the generated files as they are: `seampactGenerate` would rewrite what is checked.
run_gradle() {
  ./gradlew -PseampactJvm="$repo/jvm" -PseampactBinary="$seampact" -Pversion="$version" -x seampactGenerate "$@"
}

# Both checks run, whatever the first found, so one run names all the findings.
failed=""

run_gradle lintGeneratedSources "$@" || failed="$failed 'javac -Xlint:all -Werror'"

# The `hook-check-off` app has no tests.
if [ -f "$redaction_test" ]; then
  run_gradle test --tests com.example.consumer.GeneratedRedactionTest "$@" || failed="$failed redaction"
else
  echo "static-checks.sh: no $redaction_test in this app, so no redaction check runs."
fi

if [ -n "$failed" ]; then
  echo "static-checks.sh: failed on $file_count files:$failed." >&2
  exit 1
fi
echo "static-checks.sh: javac and the redaction check pass on $file_count files."

rm -rf "$options_contract" "$options_config" build/static-checks
