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
      description = "Contents of trayscripter's config.toml.";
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

      launchd.agents.trayscripter = {
        enable = true;
        config = {
          ProgramArguments = [ "${package}/bin/trayscripter" ];
          RunAtLoad = true;
          KeepAlive = { SuccessfulExit = false; };
          StandardOutPath = "${config.home.homeDirectory}/Library/Logs/trayscripter.log";
          StandardErrorPath = "${config.home.homeDirectory}/Library/Logs/trayscripter.log";
        };
      };
    })
  ]);
}
