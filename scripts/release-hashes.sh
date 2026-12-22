#!/bin/sh
# The current release, as `nix/release.nix`: its version and one artifact per
# system.
#
#   scripts/release-hashes.sh 0.1.0 > nix/release.nix
#
# Run it after the release is published: every artifact is downloaded once so
# `fetchurl` has the hash it needs. Windows artifacts are not used by Nix;
# macOS uses the universal DMG for both systems.
#
# The file it writes is the release a Nix install gets, whatever the crate
# version says; `{ }` there means "no release recorded" and builds from source.
# Git history keeps the earlier versions, so nothing is merged by hand.
set -eu

version=${1:?usage: release-hashes.sh <version>}
base="https://github.com/matroc/trayscripter/releases/download/v${version}"

hash_of() {
  asset=$1
  url="${base}/${asset}"
  hash=$(nix store prefetch-file --json --hash-type sha256 "$url" 2>/dev/null | jq -r .hash) || hash=
  if [ -z "$hash" ] || [ "$hash" = "null" ]; then
    printf '%s\n' "release-hashes.sh: cannot download ${url}" >&2
    exit 1
  fi
  printf '%s\n' "$hash"
}

entry() {
  system=$1
  asset=$2
  hash=$3
  printf '    %s = {\n' "$system"
  printf '      url = "%s/%s";\n' "$base" "$asset"
  printf '      hash = "%s";\n' "$hash"
  printf '    };\n'
}

linux_x86=$(hash_of trayscripter-x86_64-unknown-linux-gnu.tar.gz)
linux_arm=$(hash_of trayscripter-aarch64-unknown-linux-gnu.tar.gz)
macos=$(hash_of trayscripter-macos-universal.dmg)

cat <<'HEADER'
# The current release: its version, and the artifact each Nix system installs.
#
# Written only by `scripts/release-hashes.sh <version>` after a release is
# published. `{ }` means no release is recorded yet, and an install then builds
# from source; nothing here follows `Cargo.toml`, so a version bump during
# development never changes what a user installs. Never edit by hand.
HEADER
printf '{\n'
printf '  version = "%s";\n' "$version"
printf '  systems = {\n'
entry x86_64-linux trayscripter-x86_64-unknown-linux-gnu.tar.gz "$linux_x86"
entry aarch64-linux trayscripter-aarch64-unknown-linux-gnu.tar.gz "$linux_arm"
entry x86_64-darwin trayscripter-macos-universal.dmg "$macos"
entry aarch64-darwin trayscripter-macos-universal.dmg "$macos"
printf '  };\n'
printf '}\n'
