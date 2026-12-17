# The current release: its version, and the artifact each Nix system installs.
#
# Written only by `scripts/release-hashes.sh <version>` after a release is
# published. `{ }` means no release is recorded yet, and an install then builds
# from source; nothing here follows `Cargo.toml`, so a version bump during
# development never changes what a user installs. Never edit by hand.
{
  version = "0.1.0";
  systems = {
    x86_64-linux = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.0/trayscripter-x86_64-unknown-linux-gnu.tar.gz";
      hash = "sha256-k94RunO04KxmUhmm4/7AbjAegNsHccmlb0BMZ3dBsDU=";
    };
    aarch64-linux = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.0/trayscripter-aarch64-unknown-linux-gnu.tar.gz";
      hash = "sha256-T6/jtZE2groNuxa9PkXLAN0TQJB7OUFrHW5eozYcf+I=";
    };
    x86_64-darwin = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.0/trayscripter-x86_64-apple-darwin.tar.gz";
      hash = "sha256-xmA+iOtRHl0vvQTS3WcE1coKYi2pnzAMSm/XKtz9LSw=";
    };
    aarch64-darwin = {
      url = "https://github.com/matroc/trayscripter/releases/download/v0.1.0/trayscripter-aarch64-apple-darwin.tar.gz";
      hash = "sha256-WzsPzd9G7YruY8Z7nAAoysf9th/zAKFa1qSvf1X4luQ=";
    };
  };
}
