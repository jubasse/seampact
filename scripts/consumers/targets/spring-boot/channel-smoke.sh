#!/bin/sh
# The JVM legs of the channel smoke tests (ADR 0011 "Channel smoke tests"): with the channels `scripts/dist-smoke/cli.ts
# serve` started and its JSON line in <served>, `channel-smoke.sh <served> <gradle|maven> <work> <repository jvm/>`
# assembles the consumer for each of the release and git channels, generates and checks it from the served bundle with
# the binary `SEAMPACT_BIN` names, and expects the tampered copy served by the same channel to be refused as
# `bundle.file-hash`. The binary's bundle cache, in <work>, is emptied before each run: it is keyed by integrity, which
# the tampered copy shares. The plugin and the runtime are at the binary's version: the Gradle leg builds them from
# <repository jvm/>, the Maven leg takes them from Maven local.
set -eu

served="$1"
build_tool="$2"
work="$3"
seampact_jvm="$4"
here=$(cd "$(dirname "$0")" && pwd)
binary="${SEAMPACT_BIN:?channel-smoke.sh: set SEAMPACT_BIN to the absolute path of the seampact binary.}"
binary_sha256=$(sha256sum "$binary" | cut -d' ' -f1)
binary_version=$("$binary" --version)

integrity=$(jq -r .integrity "$served")
tampered_file=$(jq -r .tamperedFile "$served")
release_url=$(jq -r .release.url "$served")
release_tampered_url=$(jq -r .release.tamperedUrl "$served")
git_url=$(jq -r .git.url "$served")
git_tag=$(jq -r .git.tag "$served")
git_tampered_tag=$(jq -r .git.tamperedTag "$served")
git_directory=$(jq -r .git.directory "$served")

# The app is compiled for the Java the smoke runs on, so no other toolchain is needed.
java_version=$(java -XshowSettings:properties -version 2>&1 | sed -n 's/^ *java.specification.version = //p')

mkdir -p "$work"
# The binary fetches the release channel, trusting the certificate of the loopback server.
SSL_CERT_FILE=$(jq -r .release.caFile "$served")
export SSL_CERT_FILE
export SEAMPACT_CACHE_DIR="$work/bundle-cache"

release_source() {
  printf '  contract:\\n    release: { url: "%s" }\\n    integrity: %s' "$1" "$integrity"
}

git_source() {
  printf '  contract:\\n    git: { url: "%s", tag: "%s", directory: "%s" }\\n    integrity: %s' "$git_url" "$1" "$git_directory" "$integrity"
}

# Generates and checks the app in <app>, writing the output to <app>/run.log.
generate_and_check() {
  app="$1"
  rm -rf "$SEAMPACT_CACHE_DIR"

  if [ "$build_tool" = "maven" ]; then
    (cd "$app" && ./mvnw -B generate-sources io.github.jubasse.seampact:seampact-maven-plugin:check -Djava.version="$java_version" -DseampactBinary="$binary" \
      -DseampactBinarySha256="$binary_sha256" -Dseampact.version="$binary_version") > "$app/run.log" 2>&1
  else
    (cd "$app" && ./gradlew seampactGenerate seampactCheck -PjavaVersion="$java_version" -PseampactJvm="$seampact_jvm" \
      -PseampactBinary="$binary" -Pversion="$binary_version") > "$app/run.log" 2>&1
  fi
}

# Runs one case: `pass` expects a generated and checked app, `tampered` the refusal naming the tampered file.
run_case() {
  name="$1"
  source_lines="$2"
  expected="$3"
  app="$work/$name"

  rm -rf "$app"
  sh "$here/assemble.sh" "$app" "" "$build_tool"
  sh "$here/contract-source.sh" "$app" "$source_lines"

  if generate_and_check "$app"; then outcome=pass; else outcome=refused; fi

  if [ "$expected" = "pass" ] && [ "$outcome" = "pass" ]; then
    echo "$build_tool $name: generated and checked from the bundle."
  elif [ "$expected" = "tampered" ] && [ "$outcome" = "refused" ] && grep -q 'bundle.file-hash' "$app/run.log" \
    && grep -qF "$tampered_file" "$app/run.log"; then
    echo "$build_tool $name: the tampered copy is refused as bundle.file-hash, naming $tampered_file."
  else
    echo "$build_tool $name: expected $expected, the run ended $outcome; its log:" >&2
    cat "$app/run.log" >&2
    exit 1
  fi
}

run_case release "$(release_source "$release_url")" pass
run_case release-tampered "$(release_source "$release_tampered_url")" tampered
run_case git "$(git_source "$git_tag")" pass
run_case git-tampered "$(git_source "$git_tampered_tag")" tampered
