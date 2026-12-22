#!/bin/sh
# Rewrite every channel pointer for a published release.
#
#   scripts/release.sh <version> [<new-dev-version>]
#
# Run in a checkout after the release is published. It regenerates
# nix/release.nix, tap/Casks/trayscripter.rb, bucket/trayscripter.json and
# packaging/flatpak/com.trayscripter.app.yml (and the AppStream release line),
# and with a second argument bumps the crate version in Cargo.toml and
# Cargo.lock. It never commits or pushes; review `git status --short` and commit
# the result. Each generator takes the version as an argument and never reads
# Cargo.toml, so the bump below cannot change what they wrote.
set -eu

version=${1:?usage: release.sh <version> [<new-dev-version>]}
new_dev=${2:-}

sh scripts/release-hashes.sh "$version" > nix/release.nix
sh scripts/cask.sh "$version"
sh scripts/scoop-manifest.sh "$version"
sh scripts/flatpak-manifest.sh "$version" > packaging/flatpak/com.trayscripter.app.yml

if [ -n "$new_dev" ]; then
  # The first `version = "..."` line is the package's; the workspace and
  # dependency entries come after it.
  tmp=$(mktemp)
  awk -v v="$new_dev" '/^version = / && !done { print "version = \"" v "\""; done = 1; next } { print }' Cargo.toml > "$tmp"
  mv "$tmp" Cargo.toml
  # Refresh the workspace entry in Cargo.lock; fall back to the same edit when
  # cargo metadata cannot run.
  if ! cargo metadata --format-version 1 >/dev/null 2>&1; then
    tmp=$(mktemp)
    awk -v v="$new_dev" '/^name = "trayscripter"$/ { found = 1 } found && /^version = / && !done { print "version = \"" v "\""; done = 1; found = 0; next } { print }' Cargo.lock > "$tmp"
    mv "$tmp" Cargo.lock
  fi
fi

git status --short
