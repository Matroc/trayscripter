#!/bin/sh
# Everything this platform's CI job runs, plus a fresh release binary.
#
#   bash scripts/verify.sh linux     # audit, check, no-webview, page jobs, release build
#   bash scripts/verify.sh macos     # audit and check jobs, page tests, then the flake
#                                    # build (which compiles, tests and signs the bundle)
#
# Each platform is verified on its own: a `cfg` arm another platform never
# builds can fail alone, and only a run there proves it.
set -eu

mode=${1:-}
case "$mode" in
    linux|macos) ;;
    *) echo "usage: $0 linux|macos" >&2; exit 2 ;;
esac

step() {
    echo "== $*"
    "$@"
}

# The audit gate is its own CI job and reads only `Cargo.lock`, so it runs on
# every platform here. A vulnerability fails; an unmaintained or unsound crate is
# reported and does not. It fetches the advisory database, so it needs network.
if ! cargo audit --version >/dev/null 2>&1; then
    echo "cargo-audit is not installed, and CI gates on it:" >&2
    echo "  cargo install cargo-audit --locked" >&2
    exit 1
fi
step cargo audit

step cargo fmt --check
step cargo clippy --all-targets -- -D warnings

# The page tests are platform-independent, and CI runs them on Linux only, so
# Linux requires them and the other platforms run them when Node is here.
if command -v node >/dev/null 2>&1; then
    step bash scripts/test-page.sh
elif [ "$mode" = "linux" ]; then
    echo "node is required on Linux: the page tests are the CI job that checks the settings page" >&2
    exit 1
else
    echo "== page tests skipped (no node); CI runs them on Linux"
fi

if [ "$mode" = "linux" ]; then
    # The suite runs faster through the wrapper when the pid budget is low.
    step cargo test
    step cargo check --all-targets --no-default-features
    step cargo test --no-default-features
    step cargo build --release
    echo "== done: target/release/trayscripter"
else
    # `path:.` so files that are not committed yet are part of the build; a
    # flake build from `.#source` reads the git tree only. `.#default` is the
    # *released* binary — the flake's pointer, not this tree — so the gate asks
    # for the source output. The derivation compiles the release binary, runs
    # the test suite and signs the bundle.
    step nix build path:.#source
    echo "== done: result/Applications/Trayscripter.app"
fi
