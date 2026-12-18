# The nightly build

This document is for a developer or tester who wants the latest `main` without
building it. The nightly is not a user-facing build: it is a preview of what
the next release will contain, rebuilt on every push to `main`, and it may be
broken at any time.

## What it is

The `nightly` prerelease on the releases page, replaced on every push to
`main` (`.github/workflows/nightly.yml`). Its assets have stable names,
`trayscripter-<target>.tar.gz`, so a URL keeps working while its content
changes; the release also carries `SHA256SUMS` for all of them. The binaries
report `{version}+{commit}`, so a running nightly says exactly which commit it
is.

## Through Nix

`packages.<system>.nightly` installs what the release carries right now. The
artifact's hash is read from the release's `SHA256SUMS`, which is pinned in
`flake.lock` as the `nightly-sums` input (`file+https://…/SHA256SUMS`,
`flake = false`, read by `nix/nightly.nix`). Nothing is edited by hand: after a
new push, one update moves to it.

```sh
nix flake update nightly-sums   # or a plain `nix flake update`
nix build .#nightly
```

A one-off build straight from the repository uses the lock it ships:

```sh
nix build github:matroc/trayscripter#nightly
```

In a flake of your own, the home-manager module runs it when you point its
`package` at it:

```nix
programs.trayscripter.package = inputs.trayscripter.packages.${system}.nightly;
```

Without Nix, download the tarball for your target from the `nightly` release,
check it against `SHA256SUMS`, and unpack it like a release artifact.

## When it does not match

A nightly is rewritten in place, so a pinned hash goes stale as soon as it is
rebuilt: the build then fails with a hash mismatch, or the URL is gone. Both
mean the same thing: run `nix flake update nightly-sums` and build again.
