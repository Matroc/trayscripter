# Home Manager module for trayscripter.
{ self }:
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.trayscripter;
  toml = pkgs.formats.toml { };
  settings = cfg.settings // lib.optionalAttrs (cfg.pluginDirs != [ ]) {
    plugin_dirs = (cfg.settings.plugin_dirs or [ ]) ++ cfg.pluginDirs;
  };
  configFile = toml.generate "trayscripter-config.toml" settings;
  package = cfg.package;
in {
  options.programs.trayscripter = {
    enable = lib.mkEnableOption "trayscripter tray application";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      description = "The trayscripter package to run.";
    };

    settings = lib.mkOption {
      type = toml.type;
      default = { };
      description = ''
        Contents of trayscripter's config.toml, installed read-only. The app
        saves changes to config.local.toml next to it, which overrides this
        file; a key set back to the value here leaves the override.
      '';
    };

    pluginDirs = lib.mkOption {
      type = lib.types.listOf lib.types.path;
      default = [ ];
      description = "Plugin directories appended to settings.plugin_dirs.";
    };
  };

  config = lib.mkIf cfg.enable (lib.mkMerge [
    (lib.mkIf pkgs.stdenv.hostPlatform.isLinux {
      xdg.configFile."trayscripter/config.toml".source = configFile;

      # The handler entry a browser and the desktop read. `--url` hands the URL
      # to the running tray, so the handler needs no session of its own.
      xdg.dataFile."applications/trayscripter-url.desktop".text = ''
        [Desktop Entry]
        Type=Application
        Name=trayscripter URL handler
        Exec=${package}/bin/trayscripter --url %u
        NoDisplay=true
        MimeType=x-scheme-handler/trayscripter;
      '';

      # With `xdg.mimeApps` in play the association files are store symlinks,
      # which the app must not write through, so the module has to state the
      # association itself; otherwise `~/.config/mimeapps.list` names no handler
      # for the scheme and a link goes nowhere.
      xdg.mimeApps = {
        enable = lib.mkDefault true;
        defaultApplications."x-scheme-handler/trayscripter" = "trayscripter-url.desktop";
      };

      systemd.user.services.trayscripter = {
        Unit = {
          Description = "trayscripter tray app";
          After = [ "graphical-session.target" ];
          PartOf = [ "graphical-session.target" ];
        };
        Service = {
          ExecStart = "${package}/bin/trayscripter";
          Restart = "on-failure";
        };
        Install.WantedBy = [ "graphical-session.target" ];
      };
    })

    (lib.mkIf pkgs.stdenv.hostPlatform.isDarwin {
      home.file."Library/Application Support/trayscripter/config.toml".source = configFile;

      # The scheme lives in the bundle's Info.plist, so the bundle has to be in
      # place and LaunchServices has to be told about it. Running the bundle's
      # wrapper with `--register-scheme` would check the wrapper's own path
      # against the bundle, so `lsregister` is called directly.
      home.file."Applications/Trayscripter.app".source =
        "${package}/Applications/Trayscripter.app";
      home.activation.trayscripterScheme = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
        /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
          -f "${config.home.homeDirectory}/Applications/Trayscripter.app" || true
        # The launch agent below runs the store copy, which is the bundle whose
        # identity macOS must know for its notifications and its scheme.
        /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister \
          -f "${package}/Applications/Trayscripter.app" || true
      '';

      launchd.agents.trayscripter = {
        enable = true;
        config = {
          # The bundle's own executable, so LaunchServices delivers a scheme
          # URL to this running process instead of starting a second tray.
          ProgramArguments = [ "${package}/Applications/Trayscripter.app/Contents/MacOS/trayscripter" ];
          RunAtLoad = true;
          KeepAlive = { SuccessfulExit = false; };
          StandardOutPath = "${config.home.homeDirectory}/Library/Logs/trayscripter.log";
          StandardErrorPath = "${config.home.homeDirectory}/Library/Logs/trayscripter.log";
        };
      };
    })
  ]);
}
