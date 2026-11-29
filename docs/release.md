# Releasing trayscripter

One tag publishes six binaries, one per target, with checksums and a release
page. The version exists in one place — `version` in `Cargo.toml` — and
everything else reads it: the flake's derivation, the macOS bundle's
`Info.plist`, the binary's `--version`, and the release workflow's tag.

| Target | Runner |
|---|---|
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04` |
| `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` |
| `x86_64-apple-darwin` | `macos-15-intel` |
| `aarch64-apple-darwin` | `macos-15` |
| `x86_64-pc-windows-msvc` | `windows-2022` |
| `aarch64-pc-windows-msvc` | `windows-11-arm` |

## Cutting a release

1. Bump `version` in `Cargo.toml`. Nothing else carries it.
2. Prove the tree: `nix build path:.#default` (fmt, clippy and the suite in the
   sandbox) and `cargo audit`.
3. Commit, then tag and push:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

4. `.github/workflows/release.yml` builds every target, runs the suite on it,
   packages the artifact, smoke-tests the archive it just wrote, and publishes
   `v0.1.0` with six tarballs and a `SHA256SUMS` file.
5. Record the published hashes so a Nix install can use the binaries instead of
   compiling:

   ```sh
   bash scripts/release-hashes.sh 0.1.0 > nix/release.nix
   ```

   The script writes one version; keep the block of any earlier version beside
   it. Commit the result. `packages.<system>.default` then resolves to the
   published binary, and `packages.<system>.source` still builds from source.

   The tag itself does not carry these hashes — they cannot exist before the
   artifacts do — so an install that names the tag compiles from source. That is
   why the README installs the branch: the commit that records the hashes is what
   turns `default` into the published binary.

## The dry run

A `workflow_dispatch` builds all six targets and creates a **draft** release, so
the pipeline can be exercised before the tag that publishes it:

```sh
gh workflow run release.yml -f version=0.1.0
```

The draft's assets are not anonymously downloadable, which is why
`nix/release.nix` is filled after the release is published and not before: until
then `packages.<system>.default` is the source build, so no install is ever
pointed at a URL it cannot fetch.

## Verifying a published artifact

```sh
sha256sum -c --ignore-missing SHA256SUMS          # Linux and macOS
Get-FileHash trayscripter-<target>.tar.gz -Algorithm SHA256   # Windows
./trayscripter --version                           # trayscripter 0.1.0
/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' \
  Trayscripter.app/Contents/Info.plist             # macOS: the bundle agrees
/usr/bin/codesign --verify --strict Trayscripter.app   # macOS: ad-hoc signature
```

The version the binary reports must equal the tag, and the bundle's
`CFBundleShortVersionString` with it; `scripts/bundle-macos.sh` refuses to build
a bundle whose binary disagrees, because a signed bundle cannot be edited
afterwards.

The macOS copy is ad-hoc signed, not notarised: the first start needs
`System Settings` → `Privacy & Security` → `Open Anyway`, once.

## Withdrawing a release

Delete the GitHub release, then the tag:

```sh
gh release delete v0.1.0 --yes
git push origin :refs/tags/v0.1.0
git tag -d v0.1.0
```

Do not reuse the version. A published tag may already be in somebody's
`Cargo.lock`, a package cache or a mirror, and the same number would then name
two different binaries. Bump the version and release again; `nix/release.nix`
keeps the withdrawn entry only if an install still points at it.
