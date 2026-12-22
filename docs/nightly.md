# The nightly build

This document is for a developer or tester who wants the latest `main` without
building it. The nightly is not a user-facing build: it is a preview of what
the next release will contain, rebuilt on every push to `main`, and it may be
broken at any time.

## What it is

The `nightly` prerelease on the releases page, replaced on every push to
`main` by the `nightly` jobs in `.github/workflows/ci.yml`. It is published
only when the same run's gate and packaging jobs succeed. Its assets have
stable names, so a URL keeps working while its content changes:

| Platform | Asset |
|---|---|
| Linux x86_64 | `trayscripter-x86_64-unknown-linux-gnu.tar.gz` |
| Linux aarch64 | `trayscripter-aarch64-unknown-linux-gnu.tar.gz` |
| macOS (both architectures) | `trayscripter-macos-universal.dmg` |
| Windows x86_64 | `trayscripter-x86_64-pc-windows-msvc.zip` |
| Windows aarch64 | `trayscripter-aarch64-pc-windows-msvc.zip` |
| Checksums | `SHA256SUMS` |

The release also carries `SHA256SUMS` for all of them. The binaries report
`{version}+{commit}`, so a running nightly says exactly which commit it is.
The `nightly` tag is moved to the built commit on every run, and the release
page is marked prerelease with `make_latest` false, so `releases/latest` stays
on the stable release.

## Through Nix

The nightly flake is published on GitHub Pages as a tarball:
`https://matroc.github.io/trayscripter/nightly/flake.tar.gz`. It is generated
from the nightly's `SHA256SUMS` and contains `flake.nix`, `nix/binary.nix` and
`modules/home-manager.nix`; its `fetchurl` hashes are the SRI hashes of that
run's artifacts.

Declare it as a top-level input of your own flake:

```nix
{
  inputs.trayscripter.url = "tarball+https://matroc.github.io/trayscripter/nightly/flake.tar.gz";
  # optional: share the nixpkgs instance
  inputs.trayscripter.inputs.nixpkgs.follows = "nixpkgs";
}
```

Because the input is declared in your lock, a plain `nix flake update` fetches
the tarball again and moves to the newest nightly. A nested input keeps its
parent's pin, so declaring it at the top level is what makes the plain update
move it.

The stable channel stays `github:Matroc/trayscripter`; its `nix/release.nix`
points at the current release, never at the nightly.

In a home-manager configuration, the generated flake exposes the same module:

```nix
programs.trayscripter.enable = true;
# or select the nightly package explicitly
programs.trayscripter.package = inputs.trayscripter.packages.${system}.default;
```

Without Nix, download the artifact for your platform from the `nightly`
release, check it against `SHA256SUMS`, and install it like a release
artifact.

## When it does not match

A nightly is rewritten in place, so a pinned hash goes stale as soon as it is
rebuilt: the build then fails with a hash mismatch, or the URL is gone. Both
mean the same thing: run `nix flake update` and build again.
