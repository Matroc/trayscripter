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
            in base != "target" && base != ".git" && base != "result";
        };
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = [ pkgs.pkg-config ]
          ++ pkgs.lib.optional pkgs.stdenv.hostPlatform.isLinux pkgs.wrapGAppsHook3;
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
