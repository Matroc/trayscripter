# Releasing trayscripter

For the maintainer cutting a release or maintaining the distribution channels:
the release checklist, the one-time setup and secrets, and how each channel
works.

The version exists in one place — `version` in `Cargo.toml` — and the release
workflow's tag carries it in the artifact URLs. The channel pointers
(`nix/release.nix`, the Homebrew cask, the Scoop manifest, the Flatpak manifest
and its AppStream data) are written only by the scripts below, after the
release is published.

## 1. Cutting a release

1. Set `version` in `Cargo.toml` to `X.Y.Z` and commit it. It must equal the
   tag: it is what the binary reports and what the macOS bundle carries.
2. Prove the tree: `nix build path:.#source` (fmt, clippy and the suite in the
   sandbox) and `cargo audit`. `.#source`, not `.#default`: `default` is the
   *recorded release*, which is still the previous one at this point.
3. Tag and push:

   ```sh
   git tag -a vX.Y.Z -m "trayscripter X.Y.Z"
   git push origin vX.Y.Z
   ```

4. Wait for `.github/workflows/release.yml` to finish: six targets, the suite,
   packaging, smoke tests, and the published release with `SHA256SUMS`. The
   published assets are:

   | Platform | Asset |
   |---|---|
   | Linux x86_64 | `trayscripter-x86_64-unknown-linux-gnu.tar.gz` |
   | Linux aarch64 | `trayscripter-aarch64-unknown-linux-gnu.tar.gz` |
   | macOS (both architectures) | `trayscripter-universal-macos.dmg` |
   | Windows x86_64 | `trayscripter-x86_64-pc-windows-msvc.zip` |
   | Windows aarch64 | `trayscripter-aarch64-pc-windows-msvc.zip` |
   | Checksums | `SHA256SUMS` |

5. Run the channel script in a checkout on `main`:

   ```sh
   sh scripts/release.sh X.Y.Z [NEW]
   ```

   It downloads each artifact once and rewrites:

   | File | What it records |
   |---|---|
   | `nix/release.nix` | The release version and one artifact per Nix system: the Linux tarballs and the universal DMG for both Darwin systems |
   | `tap/Casks/trayscripter.rb` | The cask version and the DMG's sha256 |
   | `bucket/trayscripter.json` | The Scoop version, both Windows ZIP URLs and their sha256 |
   | `packaging/flatpak/com.trayscripter.app.yml` | The manifest with both Linux tarball URLs and sha256, and the runtime branch |
   | `packaging/flatpak/com.trayscripter.app.metainfo.xml` | The `<release version="…" date="…"/>` line (written by the Flatpak manifest generator) |

   With `NEW` as the second argument it also bumps `version` in `Cargo.toml` to
   `NEW` and refreshes the `trayscripter` entry in `Cargo.lock`, so `main` names
   the next unreleased version. That bump cannot change what anyone installs:
   each generator takes the version as an argument and never reads `Cargo.toml`.
   The script never commits or pushes.

6. Review `git status --short`, commit the rewrite, and push to `main`. The push
   triggers `deploy-tap` (for `tap/**`) and `deploy-flatpak` (for
   `packaging/flatpak/**`); the next nightly publishes the Pages nightly flake.
   `nix/release.nix` is imported by `flake.nix`, so a plain `nix flake update`
   on a consumer moves the stable release with it.
7. Verify the published artifact (see below).

### Verifying a published artifact

```sh
sha256sum -c --ignore-missing SHA256SUMS          # Linux and macOS
Get-FileHash trayscripter-<target>.zip -Algorithm SHA256   # Windows
./trayscripter --version                           # trayscripter X.Y.Z
```

- **macOS:** attach `trayscripter-universal-macos.dmg`; `lipo -archs
  Trayscripter.app/Contents/MacOS/trayscripter` lists `arm64` and `x86_64`;
  `/usr/bin/codesign --verify --strict Trayscripter.app` passes;
  `/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString'
  Trayscripter.app/Contents/Info.plist` equals the tag. The bundle is ad-hoc
  signed, not notarised.
- **Homebrew:** `brew tap matroc/trayscripter` and `brew install --cask
  trayscripter`.
- **Scoop:** `scoop bucket add trayscripter https://github.com/Matroc/trayscripter`
  and `scoop install trayscripter`.
- **Flatpak:** `flatpak remote-add --user --from
  https://matroc.github.io/trayscripter/trayscripter.flatpakrepo` and
  `flatpak install --user trayscripter com.trayscripter.app`.
- **Nix on macOS:** `nix build .#default` installs the DMG's app (the `undmg`
  path).

The version the binary reports must equal the tag, and the bundle's
`CFBundleShortVersionString` with it; `scripts/bundle-macos.sh` refuses to build
a bundle whose binary disagrees.

### The dry run

A `workflow_dispatch` builds every target and creates a **draft** release, so
the pipeline can be exercised before the tag that publishes it:

```sh
gh workflow run release.yml -f version=X.Y.Z
```

The draft's assets are not anonymously downloadable, which is why the channel
pointers are written after the release is published and not before.

### Withdrawing a release

Delete the GitHub release, then the tag:

```sh
gh release delete vX.Y.Z --yes
git push origin :refs/tags/vX.Y.Z
git tag -d vX.Y.Z
```

Do not reuse the version: a published tag may already be in a lock file, a
package cache or a mirror, and the same number would then name two different
binaries. Bump the version and release again.

Withdraw the pointers too: re-run `sh scripts/release.sh <previous version>` and
commit, so `nix/release.nix`, the cask, the Scoop manifest and the Flatpak
manifest name the release that still exists. With no earlier release, set
`nix/release.nix` to `{ }` (an install then builds from source) and remove the
cask, Scoop manifest and Flatpak release line from the tree.

## 2. Prerequisites

One-time setup, per channel.

### GitHub Pages branch

The `pages` branch is an orphan branch whose root is the Pages site, served at
`https://matroc.github.io/trayscripter/`. Create it once with an initial commit,
then set **Settings → Pages → Build and deployment → Source → GitHub Actions**.
The site is deployed by `.github/workflows/pages.yml` from that branch; the
branch-based Pages builder is not used.

The `github-pages` environment must allow `main`: open **Settings →
Environments → `github-pages` → Deployment branches and tags** and add `main`
(remove a `pages`-only policy if one was created by the branch builder). The
deployment runs on `main` even though it checks out the `pages` branch, so a
`pages`-only policy rejects it with "Branch main is not allowed to deploy to
github-pages due to environment protection rules".

```sh
git checkout --orphan pages
git rm -rf .
printf '# trayscripter\n' > README.md
git add README.md
git -c user.name=github-actions -c user.email=actions@github.com commit -m "pages"
git push origin pages
git checkout main
```

The branch holds the Flatpak OSTree repository at its root (`objects/`, `refs/`,
`config`, `summary`, `summary.sig`), `trayscripter.flatpakrepo`,
`trayscripter.flatpakref`, `nightly/flake.tar.gz` and, when present, the site
landing `index.html`. `pages.yml` creates a minimal `index.html` when the branch
has none, so the root URL serves a page instead of 404.

### The `flatpak` environment

Create an environment named `flatpak` (Settings → Environments) and restrict
its deployment branches to `main`. It holds every distribution secret and
variable: `FLATPAK_GPG_KEY`, `FLATPAK_GPG_KEY_ID` and `TAP_TOKEN`. The jobs that
read them (`deploy-flatpak.yml`'s `flatpak` and `flatpak-deploy` jobs, and
`deploy-tap.yml`'s `tap` job) declare `environment: flatpak`, so the values are
available only to those jobs on `main`. If required reviewers are configured on
the environment, each job that declares it waits for approval; leave reviewers
off to let pushes to `main` deploy unattended.

### Flatpak signing key

The Flatpak remote is signed with a dedicated GPG key with no passphrase (a
passphrase would also need a secret and loopback pinentry around Flatpak's own
gpg calls):

```sh
gpg --quick-generate-key "Trayscripter Flatpak" ed25519 sign never
fpr=$(gpg --list-secret-keys --with-colons | awk -F: '/^fpr/{print $10; exit}')
gpg --armor --export "$fpr" > packaging/flatpak/trayscripter.asc
gpg --armor --export-secret-keys "$fpr" | base64 -w0   # GitHub secret FLATPAK_GPG_KEY
```

1. Commit `packaging/flatpak/trayscripter.asc` (the public key). `.gitignore`
   ignores `*.asc` and re-includes only this path.
2. In the `flatpak` environment, add the fingerprint as variable
   `FLATPAK_GPG_KEY_ID` and the base64 output as secret `FLATPAK_GPG_KEY`
   (Settings → Environments → `flatpak`).
3. Keep a backup of the private key outside the repository, for example
   `gpg --armor --export-secret-keys "$fpr" > ~/trayscripter-flatpak-secret.asc`.
   Never place it in the tree. Losing the key means generating a new one,
   replacing `trayscripter.asc`, and republishing with `flatpak build-update-repo
   --gpg-sign=<new>`.

### Homebrew tap repository

The tap is `Matroc/homebrew-trayscripter`: a public repository whose `Casks/`
directory holds the cask. `brew tap` clones its URL argument with `git`, and
Homebrew reads casks from `Casks/**/*.rb` under the clone root.

1. Create the public repository with a README commit on `main`.
2. Create a fine-grained personal access token: resource owner `Matroc`,
   repository `homebrew-trayscripter`, permission **Contents: Read and write**.
3. Add it as environment secret `TAP_TOKEN` on the `flatpak` environment.

`deploy-tap.yml` pushes with that token; its own `permissions` is
`contents: read`.

### Secrets and variables

| Name | Kind | Environment | Used by | Purpose |
|---|---|---|---|---|
| `FLATPAK_GPG_KEY` | secret | `flatpak` | `deploy-flatpak` | Base64 of the armored private signing key |
| `FLATPAK_GPG_KEY_ID` | variable | `flatpak` | `deploy-flatpak` | Fingerprint passed to `--gpg-sign` |
| `TAP_TOKEN` | secret | `flatpak` | `deploy-tap` | Pushes the cask into `Matroc/homebrew-trayscripter` |
| `GITHUB_TOKEN` | automatic | — | `release`, `ci`, `deploy-flatpak`, `pages` | Declared per job as `contents: write` or `pages: write`; needs no setup |

### Local tools

`sh`, `nix` (flakes, `nix store prefetch-file`, `nix hash convert`), `jq` and
`gh` cover every generator and the dry run. `flatpak` and `flatpak-builder` are
needed only to verify a Flatpak locally.

### Signing

There are no Apple or Windows signing certificates. The macOS bundle is
ad-hoc signed (`codesign --sign -`) and the DMG is not notarised; the ZIP is not
Authenticode-signed.

- macOS Gatekeeper: the user right-clicks the app and chooses **Open**, or
  opens **System Settings → Privacy & Security → Open Anyway**, or runs
  `xattr -dr com.apple.quarantine /Applications/Trayscripter.app`.
- Windows SmartScreen: **More info → Run anyway**.

With certificates, the signing would go in the workflow before
`scripts/bundle-macos.sh` / `scripts/dmg-macos.sh` for macOS and before zipping
for Windows; the artifact names and channel scripts would not change.

### GNOME runtime version

`RUNTIME_VERSION` at the top of `scripts/flatpak-manifest.sh` pins the
`org.gnome.Platform` / `org.gnome.Sdk` branch (currently `51`). Bump it when a
new stable GNOME runtime is published, then re-run the generator or
`scripts/release.sh`. The runtime must carry GTK 3, libsoup 3 and WebKitGTK
4.1 (`libwebkit2gtk-4.1.so.0`); `org.gnome.Platform//51` does.

## 3. How the distribution channels work

### The `pages` branch

The Pages branch is the shared static host for both the Flatpak remote and the
nightly Nix flake. Two workflows push to it under the same concurrency group
(`pages`, never cancelled) so their commits never interleave:

- `deploy-flatpak.yml` writes the OSTree repository at the root, the two
  `.flatpakrepo`/`.flatpakref` files, and the summary.
- `ci.yml` (its nightly jobs) writes `nightly/flake.tar.gz`.

The repository files are rebuilt from the downloaded per-arch artifacts, never
edited by hand.

`pages.yml` deploys that branch after a successful non-PR `ci` or
`deploy-flatpak` run on `main`, or by manual dispatch. It checks out `pages`,
runs `actions/configure-pages`, uploads the tree with
`actions/upload-pages-artifact` and deploys with `actions/deploy-pages`. Pages
must be configured with Source **GitHub Actions**; this replaces the managed
branch builder and its deprecated Node 20 artifact action.

### The release workflow

`.github/workflows/release.yml` runs on a `v*` tag push or `workflow_dispatch`:

| Target | Runner |
|---|---|
| `x86_64-unknown-linux-gnu` | `ubuntu-24.04` |
| `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` |
| `x86_64-apple-darwin` | `macos-15-intel` |
| `aarch64-apple-darwin` | `macos-15` |
| `x86_64-pc-windows-msvc` | `windows-2022` |
| `aarch64-pc-windows-msvc` | `windows-11-arm` |

- Linux packages a `.tar.gz` with the binary and licence files.
- macOS runs the suite natively on both runners. The arm64 runner also installs
  the x86_64 target, builds both slices, merges them with `lipo`, runs
  `scripts/bundle-macos.sh` once on the universal binary (which also ad-hoc
  signs it), builds the DMG with `scripts/dmg-macos.sh`, and uploads
  `trayscripter-universal-macos.dmg`. The Intel runner runs the gate and native
  x86 tests only.
- Windows packages a `.zip` with the binary and licence files, using `pwsh`
  `Compress-Archive`.
- Every archive is smoke-tested before upload: the Linux tarball by listing its
  contents and running `--version`, the Windows ZIP by extracting it and
  checking the exit code (the release build has no console) and its file names,
  and the macOS DMG by checking its filesystem is HFS+, mounting it, running
  `--version`, verifying the signature and checking `lipo -archs` lists both
  `arm64` and `x86_64`.
- `release` downloads the `trayscripter-*` artifacts, writes `SHA256SUMS` over
  `*.tar.gz *.dmg *.zip`, and publishes the release (draft on dispatch).

### The nightly jobs

`.github/workflows/ci.yml` runs on every push to `main`, every pull request and
`workflow_dispatch`. Pull requests run only the gate (`audit`, the `check`
matrix, `no-webview` and `page`). A push to `main` or a dispatch also runs the
release build and packaging inside the same `check` matrix jobs, then
`publish`; every job in the run must pass before `publish` starts.

The `check` matrix runs the suite on the six targets, then builds
`cargo build --release --target <target>`, packages the same artifact names as
a release — Linux `.tar.gz`, the universal macOS DMG, Windows `.zip` — and
smoke-tests each archive. On macOS the arm64 job cross-builds the x86_64 slice,
merges both with `lipo`, bundles and ad-hoc signs the universal app, builds the
DMG, and smoke-tests it; the Intel job is check-only. The `publish` job:

1. Writes `SHA256SUMS`.
2. Runs `scripts/nightly-flake.sh dist snap` and commits `snap/flake.tar.gz` to
   `pages/nightly/flake.tar.gz`.
3. Moves the `nightly` tag to the built commit.
4. Replaces the assets on the rolling `nightly` prerelease
   (`make_latest: false`, so `releases/latest` stays on the stable release).

The binaries report `{version}+{commit}`; the macOS bundle keeps the plain
version in its plist. Job-level concurrency cancels superseded check jobs per
target while `publish` stays in the non-cancelling `pages` group.

### Nix: stable and nightly

`nix/release.nix` is part of the source tree and is imported by `flake.nix`, so
a consumer's plain `nix flake update` re-evaluates it and moves to the release
it names. `scripts/release-hashes.sh` writes it from the published artifacts:
the Linux tarballs and the universal DMG (both Darwin systems share the DMG;
Windows artifacts are not used by Nix). `nix/binary.nix` unpacks the tarball on
Linux and the DMG with `undmg` on macOS. `scripts/dmg-macos.sh` creates the DMG
with an HFS+ filesystem (`-fs HFS+`) because `undmg` cannot read APFS.

The nightly is not in this flake. `scripts/nightly-flake.sh` generates a
self-contained flake tarball (with `nix/binary.nix` and
`modules/home-manager.nix` copied in) whose `fetchurl` hashes come from the
nightly `SHA256SUMS`, and publishes it at
`https://matroc.github.io/trayscripter/nightly/flake.tar.gz`. A consumer
declares that tarball as a top-level input, so a plain `nix flake update` moves
the nightly with it. See [nightly.md](nightly.md).

### Homebrew tap

`scripts/cask.sh <version>` downloads the universal DMG, converts the hash to
hex and writes `tap/Casks/trayscripter.rb` in this repository. A push to `main`
touching `tap/**` runs `deploy-tap.yml`, which clones
`Matroc/homebrew-trayscripter` with `TAP_TOKEN`, copies `tap/.` over it, commits
and pushes. Homebrew's one-argument tap form
`brew tap matroc/trayscripter` resolves to that repository because its name is
`homebrew-trayscripter`; the cask's `caveats` explains the unsigned first
start.

### Scoop

`bucket/trayscripter.json` is a Scoop manifest for both Windows ZIPs.
`scripts/scoop-manifest.sh <version>` fetches each ZIP once and writes the
version, architecture URLs and hex hashes; `checkver: "github"` and
`autoupdate` point at the release URLs. Scoop searches `bucket/` in a bucket
repository, so `scoop bucket add trayscripter
https://github.com/Matroc/trayscripter` then `scoop install trayscripter`
works. There is no winget or Chocolatey manifest.

### Flatpak

`packaging/flatpak/` holds the manifest (`com.trayscripter.app.yml`), AppStream
data (`com.trayscripter.app.metainfo.xml`), desktop entry, 256×256 icon and the
public signing key. `scripts/flatpak-manifest.sh <version>` writes the manifest
to stdout, with the two Linux tarballs as per-arch archive sources and their
sha256, and rewrites the `<release>` line of the metainfo file. With
`--source-dir` it uses local tarballs (`type: archive`, `path:`) instead of the
release URLs; the workflow uses that form after downloading the release assets.

The app id is `com.trayscripter.app`. The manifest runs on `org.gnome.Platform`
(the runtime carries WebKitGTK 4.1, GTK 3 and libsoup 3) and asks for
`--share=ipc`, Wayland or fallback X11, the StatusNotifierWatcher name, and
create access to the XDG config/data directories, so plugins in
`~/.local/share/trayscripter/Plugins` are visible.

`deploy-flatpak.yml` runs on a push to `main` touching `packaging/flatpak/**`:

1. `flatpak` matrix builds each architecture in turn: downloads both Linux
   tarballs (the manifest declares a per-architecture archive source for each),
   regenerates the manifest with `--source-dir`, installs the runtime/SDK,
   imports the signing key, runs `flatpak-builder
   --repo=… --gpg-sign=<id> --default-branch=stable`, runs `flatpak
   build-update-repo --gpg-sign=<id>`, and uploads the repository artifact.
2. `flatpak-deploy` downloads both repositories, clones `pages`, merges
   `objects/` and `refs/` into it, runs `flatpak build-update-repo --gpg-sign`
   with the title and default branch, writes `trayscripter.flatpakrepo` and
   `trayscripter.flatpakref` with the base64 public key, commits and pushes.

Users add the remote with `flatpak remote-add --user --from
https://matroc.github.io/trayscripter/trayscripter.flatpakrepo` and install
`com.trayscripter.app`.

### Scripts reference

| Script | Arguments | Reads / writes | Called by |
|---|---|---|---|
| `scripts/release.sh` | `<version> [<new-dev-version>]` | Runs the four generators below; optionally edits `Cargo.toml` and `Cargo.lock` | Maintainer after a release |
| `scripts/release-hashes.sh` | `<version>` | Downloads the Linux tarballs and macOS DMG; writes `nix/release.nix` to stdout | `release.sh` |
| `scripts/cask.sh` | `<version>` | Downloads the DMG; writes `tap/Casks/trayscripter.rb` | `release.sh` |
| `scripts/scoop-manifest.sh` | `<version>` | Downloads the Windows ZIPs; writes `bucket/trayscripter.json` | `release.sh` |
| `scripts/flatpak-manifest.sh` | `<version> [--source-dir <dir>]` | Downloads (or hashes local) Linux tarballs; writes the manifest to stdout; rewrites the metainfo release line | `release.sh`, `deploy-flatpak.yml` |
| `scripts/nightly-flake.sh` | `<dist-dir> <out-dir>` | Reads `dist/SHA256SUMS` and `Cargo.toml`; writes `flake.nix`, copies `nix/binary.nix` and `modules/home-manager.nix`, packs `flake.tar.gz` | `ci.yml` |
| `scripts/bundle-macos.sh` | `<binary> <out-dir> <version>` | Builds and ad-hoc signs `Trayscripter.app` | `release.yml`, `ci.yml` |
| `scripts/dmg-macos.sh` | `<app> <out-dir> <file-name>` | Builds the drag-to-Applications HFS+ DMG with `hdiutil -fs HFS+` | `ci.yml`, `release.yml` |
