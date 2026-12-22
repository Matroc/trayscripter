#!/bin/sh
# Generate the Pages-hosted nightly flake tarball from a built dist directory.
#
#   scripts/nightly-flake.sh <dist-dir> <out-dir>
#
# `<dist-dir>` holds the nightly artifacts and the `SHA256SUMS` file the
# publish job wrote; `<out-dir>` receives `flake.nix`, `nix/binary.nix`,
# `modules/home-manager.nix` and the packed `flake.tar.gz`. No flake.lock is
# written: the consumer's lock pins this flake and resolves its nixpkgs input.
set -eu

dist=${1:?usage: nightly-flake.sh <dist-dir> <out-dir>}
out=${2:?usage: nightly-flake.sh <dist-dir> <out-dir>}

[ -f "$dist/SHA256SUMS" ] || {
  printf '%s\n' "nightly-flake.sh: no ${dist}/SHA256SUMS" >&2
  exit 1
}

version=$(awk -F'"' '/^version/{print $2; exit}' Cargo.toml)
[ -n "$version" ] || {
  printf '%s\n' "nightly-flake.sh: no version in Cargo.toml" >&2
  exit 1
}
sha=${GITHUB_SHA:-local}
short=$(printf '%s' "$sha" | cut -c1-7)

sri_of() {
  asset=$1
  hex=$(awk -v a="$asset" '$2 == a { print $1; exit }' "$dist/SHA256SUMS")
  if [ -z "$hex" ]; then
    printf '%s\n' "nightly-flake.sh: no checksum for ${asset} in ${dist}/SHA256SUMS" >&2
    exit 1
  fi
  printf 'sha256-%s' "$(printf '%s' "$hex" | xxd -r -p | base64 -w0)"
}

linux_x86=$(sri_of trayscripter-x86_64-unknown-linux-gnu.tar.gz)
linux_arm=$(sri_of trayscripter-aarch64-unknown-linux-gnu.tar.gz)
macos=$(sri_of trayscripter-universal-macos.dmg)

mkdir -p "$out/nix" "$out/modules"
cp nix/binary.nix "$out/nix/binary.nix"
cp modules/home-manager.nix "$out/modules/home-manager.nix"

cat > "$out/flake.nix" <<EOF
{
  description = "trayscripter nightly ${version}+${short}";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }:
    let
      systems = [ "aarch64-linux" "x86_64-linux" "aarch64-darwin" "x86_64-darwin" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.\${system} system);
      artifacts = {
        x86_64-linux = { asset = "trayscripter-x86_64-unknown-linux-gnu.tar.gz"; hash = "${linux_x86}"; };
        aarch64-linux = { asset = "trayscripter-aarch64-unknown-linux-gnu.tar.gz"; hash = "${linux_arm}"; };
        x86_64-darwin = { asset = "trayscripter-universal-macos.dmg"; hash = "${macos}"; };
        aarch64-darwin = { asset = "trayscripter-universal-macos.dmg"; hash = "${macos}"; };
      };
    in {
      packages = forAll (pkgs: system: {
        default = pkgs.callPackage ./nix/binary.nix {
          version = "nightly";
          src = pkgs.fetchurl {
            url = "https://github.com/Matroc/trayscripter/releases/download/nightly/\${artifacts.\${system}.asset}";
            hash = artifacts.\${system}.hash;
          };
        };
      });
      homeManagerModules.default = { ... }: {
        imports = [ (import ./modules/home-manager.nix { inherit self; }) ];
      };
      homeModules.default = self.homeManagerModules.default;
    };
}
EOF

tar -czf "$out/flake.tar.gz" -C "$out" flake.nix nix modules
