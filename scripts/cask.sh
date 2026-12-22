#!/bin/sh
# The Homebrew cask for a published release, written to
# `tap/Casks/trayscripter.rb`.
#
#   scripts/cask.sh 0.1.0
#
# Run it after the release is published: the universal DMG is downloaded once
# so the cask carries the sha256 Homebrew checks. It prints the path it wrote.
set -eu

version=${1:?usage: cask.sh <version>}
url="https://github.com/Matroc/trayscripter/releases/download/v${version}/trayscripter-universal-macos.dmg"
sri=$(nix store prefetch-file --json --hash-type sha256 "$url" 2>/dev/null | jq -r .hash) || sri=
if [ -z "$sri" ] || [ "$sri" = "null" ]; then
  printf '%s\n' "cask.sh: cannot download ${url}" >&2
  exit 1
fi
hex=$(nix hash convert --hash-algo sha256 --to base16 "$sri")

mkdir -p tap/Casks
cat > tap/Casks/trayscripter.rb <<EOF
cask "trayscripter" do
  version "${version}"
  sha256 "${hex}"

  url "https://github.com/Matroc/trayscripter/releases/download/v#{version}/trayscripter-universal-macos.dmg"
  name "Trayscripter"
  desc "Menu bar tray for xbar and SwiftBar plugins"
  homepage "https://github.com/Matroc/trayscripter"

  app "Trayscripter.app"

  caveats <<~EOS
    This app is not signed. On first start, right-click it in Finder and
    choose Open, or run:
      xattr -dr com.apple.quarantine /Applications/Trayscripter.app
  EOS
end
EOF
printf '%s\n' tap/Casks/trayscripter.rb
