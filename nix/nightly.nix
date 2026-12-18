# The rolling nightly: the artifact the `nightly` release carries right now.
#
# The nightly assets have stable names, so the only thing that changes is
# their hash. It comes from the SHA256SUMS file the release carries, pinned as
# the `nightly-sums` flake input: `nix flake update nightly-sums` re-pins it,
# and nothing else has to be edited.
{
  lib,
  stdenv,
  fetchurl,
  callPackage,
  sums,
}:
let
  targets = {
    x86_64-linux = "x86_64-unknown-linux-gnu";
    aarch64-linux = "aarch64-unknown-linux-gnu";
    x86_64-darwin = "x86_64-apple-darwin";
    aarch64-darwin = "aarch64-apple-darwin";
  };
  system = stdenv.hostPlatform.system;
  target = targets.${system} or (throw "trayscripter: no nightly artifact for ${system}");
  asset = "trayscripter-${target}.tar.gz";
  matches = builtins.filter (line: lib.hasSuffix "  ${asset}" line) (
    lib.splitString "\n" (builtins.readFile sums)
  );
  line =
    if matches == [ ] then
      throw "trayscripter: ${asset} is not in the nightly SHA256SUMS; run `nix flake update nightly-sums`"
    else
      builtins.head matches;
  hex = builtins.head (lib.splitString " " line);
in
callPackage ./binary.nix {
  version = "nightly";
  src = fetchurl {
    url = "https://github.com/Matroc/trayscripter/releases/download/nightly/${asset}";
    hash = builtins.convertHash {
      hash = "sha256:${hex}";
      toHashFormat = "sri";
    };
  };
}
