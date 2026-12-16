# Home Manager module:
#   programs.qxp-tui = {
#     enable = true;
#     settings = {
#       icons = "nerd";
#       download_dir = "~/Downloads";
#       notify = true;
#       receipts = true;
#       device_name = "Laptop terminal";
#       pictures = true;
#     };
#   };
# Every key is described in `qxp-tui --help` (src/guide.txt).
self:
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.qxp-tui;
  toml = pkgs.formats.toml { };
in
{
  options.programs.qxp-tui = {
    enable = lib.mkEnableOption "qxp-tui, the qxp chat client for the terminal";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.qxp-tui;
      description = "The qxp-tui package.";
    };

    settings = lib.mkOption {
      type = toml.type;
      default = { };
      description = "Contents of {file}`~/.config/qxp-tui/config.toml`.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];

    xdg.configFile."qxp-tui/config.toml" = lib.mkIf (cfg.settings != { }) {
      source = toml.generate "qxp-tui-config.toml" cfg.settings;
    };
  };
}
