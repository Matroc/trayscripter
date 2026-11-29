{
  description = "trayscripter — SwiftBar/xbar/BitBar compatible system tray app";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "aarch64-linux" "x86_64-linux" "aarch64-darwin" "x86_64-darwin" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      package = pkgs: pkgs.rustPlatform.buildRustPackage {
        pname = "trayscripter";
        version = "0.1.0";
        src = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter = path: _type:
            let base = builtins.baseNameOf (toString path);
            in base != "target" && base != ".git" && base != "result"
               && !(pkgs.lib.hasPrefix "target-" base);
        };
        cargoLock.lockFile = ./Cargo.lock;
        # `dbus` is a test dependency: the notification tests start a private
        # session bus, and the build sandbox has no session of its own.
        nativeBuildInputs = [ pkgs.pkg-config pkgs.clippy pkgs.rustfmt ]
          ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
            pkgs.wrapGAppsHook3
            pkgs.dbus
          ];
        # The check phase is `cargo test`; lint before it, so a warning fails the
        # Nix build exactly as it fails CI. Without this the only gate was a
        # separate manual command nobody is forced to run.
        preCheck = ''
          cargo fmt --check
          cargo clippy --all-targets -- -D warnings
        '';
        buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
          pkgs.gtk3
          pkgs.webkitgtk_4_1
          pkgs.libsoup_3
          pkgs.libxkbcommon
          pkgs.libx11
          pkgs.libGL
          pkgs.wayland
          pkgs.xorg.libXcursor
          pkgs.xorg.libXi
          pkgs.xorg.libXrandr
        ];
        # macOS registers a URL scheme through a bundle's `Info.plist`, and the
        # bundle is what LaunchServices activates, so the package ships a
        # `Trayscripter.app`. The same script the release workflow uses writes
        # it, so there is one bundle definition.
        postInstall = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isDarwin ''
          bash ./scripts/bundle-macos.sh "$out/bin/trayscripter" "$out/Applications"
        '';
        # `fixupPhase` rewrites the binary (strip, install_name_tool), which
        # invalidates a signature made in `postInstall`; sign the assembled
        # bundle last. macOS's notification center refuses an unsigned app.
        # Signed absolutely: a Nix build's PATH does not carry /usr/bin, and an
        # unsigned bundle is refused by `UNUserNotificationCenter`.
        postFixup = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isDarwin ''
          /usr/bin/codesign --force --sign - "$out/Applications/Trayscripter.app"
        '';
      };
    in {
      packages = forAll (pkgs:
        let pkg = package pkgs;
        in {
          default = pkg;
          trayscripter = pkg;
        });

      homeManagerModules.default = { ... }: {
        imports = [ (import ./modules/home-manager.nix { inherit self; }) ];
      };
      homeModules.default = self.homeManagerModules.default;
    };
}
