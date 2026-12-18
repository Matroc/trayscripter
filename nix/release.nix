# The current release: its version, and the artifact each Nix system installs.
#
# Written only by `scripts/release-hashes.sh <version>` after a release is
# published. `{ }` means no release is recorded yet, and an install then builds
# from source; nothing here follows `Cargo.toml`, so a version bump during
# development never changes what a user installs. Never edit by hand.
{
  version = "0.1.1";
  systems = {
    x86_64-linux = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.1/trayscripter-x86_64-unknown-linux-gnu.tar.gz";
      hash = "sha256-gEJKazucFlL84tvbgKUjyAWlp3pMDgI8hxhDg1rwCJg=";
    };
    aarch64-linux = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.1/trayscripter-aarch64-unknown-linux-gnu.tar.gz";
      hash = "sha256-qrfH0qtR3DrbAeannp9JSep2uQVA5YpRA/dHZRB7WzA=";
    };
    x86_64-darwin = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.1/trayscripter-x86_64-apple-darwin.tar.gz";
      hash = "sha256-ysw1Ee+jnhAMPzmbjXfPrMEX5KzvePI7B2Gy0Bl8BWw=";
    };
    aarch64-darwin = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.1/trayscripter-aarch64-apple-darwin.tar.gz";
      hash = "sha256-XMsqtYLokUlu1OuIgGRqU+DN+s0TY70Xxk9j7GSNKA8=";
    };
  };
}
