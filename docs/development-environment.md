# Development environment

## Base

| Item | Value |
|---|---|
| Distribution | Manjaro ARM |
| `PRETTY_NAME` | `Manjaro ARM` |
| Architecture | `aarch64` |
| Kernel | `6.16.10-200.fc42.aarch64` |
| Rust | `rustc 1.90.0 (1159e78c4 2025-09-14)` |
| Cargo | `cargo 1.90.0 (840b83a10 2025-07-30)` |
| GTK 3 | `3.24.41` |
| jq | `jq-1.7.1` |

## Installed packages and tools

| Package | Version | Install command | Purpose | OS package? |
|---|---|---|---|---|
| `gtk3` | `1:3.24.41-1` | pre-installed | GTK 3 headers/runtime required by `tao`; also provides `pkg-config` metadata for `gtk+-3.0` | yes (`pacman`) |
| `pkgconf` | `2.1.0-2` | pre-installed | `pkg-config` provider for native dependency discovery | yes (`pacman`) |
| `gcc` | `12.1.0-2.1` | pre-installed | C toolchain/linker for build scripts and native dependencies | yes (`pacman`) |
| `jq` | `1.7.1-1` | `pacman -S --noconfirm jq` | JSON assertions in verification commands | yes (`pacman`) |
| `rustup` | `1.26.0-5` | `pacman -S --noconfirm rustup` | Rust toolchain manager; distribution `rust` is 1.76, below the required 1.90 | yes (`pacman`) |
| Rust toolchain `1.90.0` | `1.90.0 (1159e78c4 2025-09-14)` | `rustup toolchain install 1.90.0 --profile minimal --component rustfmt,clippy` | Compiler, Cargo, rustfmt and clippy | no (`rustup`) |
| Rust std `x86_64-pc-windows-msvc` | `1.90.0` | `rustup target add x86_64-pc-windows-msvc` | `cargo check`/`cargo clippy` for the Windows `cfg` paths | no (`rustup`) |
| Rust std `aarch64-apple-darwin` | `1.90.0` | `rustup target add aarch64-apple-darwin` | `cargo check`/`cargo clippy` for the macOS `cfg` paths | no (`rustup`) |
| `oniguruma` | `6.9.9-1` | installed as a `jq` dependency | Regular-expression library used by `jq` | yes (`pacman`) |

## Notes

- `rustup` set `1.90.0` as the default toolchain; `rustc --version` reports 1.90.0 in a fresh shell.
- No WebKitGTK or other dependency used only by planned features is installed.
- Nix is not installed in this VM. Nix flake checks are run by the user on Nix machines and are reported as unverified in the hand-off.
