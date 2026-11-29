#!/bin/sh
# The released-artifact hashes of one version, as `nix/release.nix`.
#
#   scripts/release-hashes.sh 0.1.0 > nix/release.nix
#
# Run it after the release is published: every tarball is downloaded once so
# `fetchurl` has the hash it needs. The Windows artifacts are not used by Nix.
#
# The output covers one version. A release that follows an earlier one needs
# that version's block kept beside the new one; `docs/release.md` says so.
set -eu

version=${1:?usage: release-hashes.sh <version>}
base="https://github.com/matroc/trayscripter/releases/download/v${version}"

hash_of() {
  target=$1
  url="${base}/trayscripter-${target}.tar.gz"
  hash=$(nix store prefetch-file --json --hash-type sha256 "$url" 2>/dev/null | jq -r .hash) || hash=
  if [ -z "$hash" ] || [ "$hash" = "null" ]; then
    printf '%s\n' "release-hashes.sh: cannot download ${url}" >&2
    exit 1
  fi
  printf '%s\n' "$hash"
}

entry() {
  system=$1
  target=$2
  hash=$(hash_of "$target")
  printf '    %s = {\n' "$system"
  printf '      url = "%s/trayscripter-%s.tar.gz";\n' "$base" "$target"
  printf '      hash = "%s";\n' "$hash"
  printf '    };\n'
}

cat <<'HEADER'
# The released artifacts, per version and system.
#
# Written by `scripts/release-hashes.sh <version>` once a release is published;
# a version that is absent here builds from source instead, so an install
# always resolves to something.
HEADER
printf '{\n'
printf '  "%s" = {\n' "$version"
entry x86_64-linux x86_64-unknown-linux-gnu
entry aarch64-linux aarch64-unknown-linux-gnu
entry x86_64-darwin x86_64-apple-darwin
entry aarch64-darwin aarch64-apple-darwin
printf '  };\n'
printf '}\n'
