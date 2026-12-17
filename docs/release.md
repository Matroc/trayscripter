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

1. Set `version` in `Cargo.toml` to the version you are releasing. It must equal
   the tag: it is what the binary reports and what the macOS bundle carries.
   Nothing else in the tree holds it.
2. Prove the tree: `nix build path:.#source` (fmt, clippy and the suite in the
   sandbox) and `cargo audit`. `.#source`, not `.#default`: `default` is the
   *recorded release*, which is still the previous one at this point.
3. Commit, then tag and push:

   ```sh
   git tag -a v0.1.0 -m "trayscripter 0.1.0"
   git push origin v0.1.0
   ```

4. `.github/workflows/release.yml` builds every target, runs the suite on it,
   packages the artifact, smoke-tests the archive it just wrote, and publishes
   `v0.1.0` with six tarballs and a `SHA256SUMS` file.
5. Point Nix at the release — this is the only step that changes what a `nix
   profile install` gets:

   ```sh
   bash scripts/release-hashes.sh 0.1.0 > nix/release.nix
   ```

   The script downloads each tarball once and writes one file: the version and
   the four artifact hashes. It replaces the file whole; git history keeps the
   earlier releases, so nothing is merged by hand. Commit it.

   That commit is what makes `packages.<system>.default` the released binary on
   every revision after it. A revision from before it — including the tag
   itself — has `{ }` there and builds from source, which is why the README
   installs the branch and not the tag.

6. Bump `version` in `Cargo.toml` to what comes next, so development builds and
   bug reports name an unreleased version:

   ```sh
   # 0.1.0 released; main now reads 0.2.0
   ```

   The bump cannot change what anyone installs: `nix/release.nix` names the
   release, not `Cargo.toml`. Commit it as its own change.

## The dry run

A `workflow_dispatch` builds all six targets and creates a **draft** release, so
the pipeline can be exercised before the tag that publishes it:

```sh
gh workflow run release.yml -f version=0.1.0
```

The draft's assets are not anonymously downloadable, which is why
`nix/release.nix` is written after the release is published and not before: until
then `default` builds from source, so no install is pointed at a URL it cannot
fetch.

## Nightly builds

Every push to `main` that passes `ci` republishes the `nightly` prerelease:
`.github/workflows/nightly.yml` builds the same six targets from that exact
commit, packages them, smoke-tests each archive and replaces the assets on one
rolling release page. It skips the suite because `ci` has just run it on the same
SHA; a nightly whose `ci` failed is never published.

- Assets: `trayscripter-<target>.tar.gz` plus `SHA256SUMS`, replaced each time.
- Identity: those binaries report `{version}+{commit}` (`--version`), while the
  macOS bundle keeps the plain version in its plist.
- Not a release: the page is marked prerelease and `make_latest` is false, so
  the releases page and `releases/latest` stay on the stable release. A nightly
  is never recorded in `nix/release.nix`, so no Nix install can be pointed at a
  mutable asset.
- The tag `nightly` stays where the first nightly was created; the body names the
  commit the current assets come from.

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
two different binaries. Bump the version and release again.

Withdraw the pointer too: rerun `scripts/release-hashes.sh <previous version>` so
`nix/release.nix` names the release that is still there, or reset the file to
`{ }` when there is none — an install then builds from source instead of
fetching an asset that no longer exists.
