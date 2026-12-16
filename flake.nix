{
  description = "qxp: the desktop app and the terminal client for Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      each = f: nixpkgs.lib.genAttrs
        [ "x86_64-linux" "aarch64-linux" ]
        (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: {
        # The terminal client: `nix build .#qxp-tui`.
        qxp-tui = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp-tui";
          version = "0.0.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp-tui" ];
          doCheck = false;
          # nixpkgs has rustls's crypto (aws-lc-sys) and SQLite link its own.
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.aws-lc pkgs.sqlite ];
          meta = {
            description = "qxp chat in the terminal";
            mainProgram = "qxp-tui";
            platforms = pkgs.lib.platforms.linux;
          };
        };

        default = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp-app";
          version = "0.0.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp-app" ];

          # The tests are the workspace's, run by `cargo test`; none are the app's.
          doCheck = false;

          nativeBuildInputs = [ pkgs.pkg-config pkgs.wrapGAppsHook3 ];
          inherit (import ./crates/qxp-app/runtime.nix pkgs) buildInputs preFixup;

          # The launcher entry and icon, found by any desktop's app menu.
          postInstall = ''
            install -Dm644 crates/qxp-app/qxp.desktop $out/share/applications/qxp.desktop
            install -Dm644 web/icons/icon-512.png $out/share/icons/hicolor/512x512/apps/qxp.png
          '';

          meta = {
            description = "qxp chat in a tray window";
            mainProgram = "qxp-app";
            platforms = pkgs.lib.platforms.linux;
          };
        };
      });

      # programs.qxp-tui: the package and its config.toml.
      homeManagerModules.qxp-tui = import ./crates/qxp-tui/hm-module.nix self;
    };
}
