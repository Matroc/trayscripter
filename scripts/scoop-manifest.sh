#!/bin/sh
# The Windows Scoop manifest for a published release, written to
# `bucket/trayscripter.json`.
#
#   scripts/scoop-manifest.sh 0.1.0
#
# Run it after the release is published: both Windows ZIPs are downloaded once
# so the manifest carries the hash Scoop checks. It prints the path it wrote.
set -eu

version=${1:?usage: scoop-manifest.sh <version>}
base="https://github.com/Matroc/trayscripter/releases/download/v${version}"

hash_of() {
  target=$1
  url="${base}/trayscripter-${target}.zip"
  sri=$(nix store prefetch-file --json --hash-type sha256 "$url" 2>/dev/null | jq -r .hash) || sri=
  if [ -z "$sri" ] || [ "$sri" = "null" ]; then
    printf '%s\n' "scoop-manifest.sh: cannot download ${url}" >&2
    exit 1
  fi
  nix hash convert --hash-algo sha256 --to base16 "$sri"
}

hash64=$(hash_of x86_64-pc-windows-msvc)
hasharm=$(hash_of aarch64-pc-windows-msvc)

mkdir -p bucket
cat > bucket/trayscripter.json <<EOF
{
  "version": "${version}",
  "description": "Menu bar tray for xbar/SwiftBar plugins",
  "homepage": "https://github.com/Matroc/trayscripter",
  "license": "MIT",
  "architecture": {
    "64bit": { "url": "${base}/trayscripter-x86_64-pc-windows-msvc.zip", "hash": "${hash64}" },
    "arm64": { "url": "${base}/trayscripter-aarch64-pc-windows-msvc.zip", "hash": "${hasharm}" }
  },
  "bin": "trayscripter.exe",
  "checkver": "github",
  "autoupdate": {
    "architecture": {
      "64bit": { "url": "https://github.com/Matroc/trayscripter/releases/download/v\$version/trayscripter-x86_64-pc-windows-msvc.zip" },
      "arm64": { "url": "https://github.com/Matroc/trayscripter/releases/download/v\$version/trayscripter-aarch64-pc-windows-msvc.zip" }
    }
  }
}
EOF
printf '%s\n' bucket/trayscripter.json
