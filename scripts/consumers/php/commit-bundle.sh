#!/bin/sh
# Commits the contract bundle `bundle.sh` wrote to <bundled> into the local git repository <repository>, tagged v1.0.0,
# which an app's config reads as a git source: `commit-bundle.sh <bundled> <repository> <message>`. A repository that
# exists is kept, so the apps of one work directory read the same commit.
set -eu

bundled="$1"
repository="$2"
message="$3"

if [ -d "$repository" ]; then
  exit 0
fi

mkdir -p "$repository"
cp -R "$bundled/bundle" "$repository/bundle"
git -C "$repository" init -q
git -C "$repository" add bundle
git -C "$repository" -c user.name=seampact -c user.email=seampact@localhost commit -qm "$message"
git -C "$repository" tag v1.0.0
