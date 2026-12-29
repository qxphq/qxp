{
  description = "qxp: the desktop app, the terminal client, the command line client and the relay for Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      # The one version: [workspace.package] in Cargo.toml.
      version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
      each = f: nixpkgs.lib.genAttrs
        [ "x86_64-linux" "aarch64-linux" ]
        (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: {
        # The terminal client: `nix build .#qxp`.
        qxp = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp";
          inherit version;
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp" ];
          doCheck = false;
          # nixpkgs has rustls's crypto (aws-lc-sys) and SQLite link its own.
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.aws-lc pkgs.sqlite ];
          meta = {
            description = "qxp chat in the terminal";
            mainProgram = "qxp";
            platforms = pkgs.lib.platforms.linux;
          };
        };

        # The command line client for people and agents: `nix build .#qxp-cli`.
        qxp-cli = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp-cli";
          inherit version;
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp-cli" ];
          doCheck = false;
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.aws-lc pkgs.sqlite ];
          meta = {
            description = "qxp chat from the command line";
            mainProgram = "qxp-cli";
            platforms = pkgs.lib.platforms.linux;
          };
        };

        # The relay server: `nix build .#qxp-relay`.
        qxp-relay = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp-relay";
          inherit version;
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp-relay" ];
          doCheck = false;
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [ pkgs.aws-lc pkgs.sqlite ];
          meta = {
            description = "qxp relay server";
            mainProgram = "qxp-relay";
            platforms = pkgs.lib.platforms.linux;
          };
        };

        default = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp-app";
          inherit version;
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp-app" ];

          # The tests are the workspace's, run by `cargo test`.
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
      homeManagerModules.qxp-tui = import ./crates/qxp/hm-module.nix self;

      # Every crate's build and tests: `nix develop -c cargo test -p <crate>`.
      # wasm-bindgen-cli is the version Cargo.lock pins, and rustc has the
      # wasm32-unknown-unknown target scripts/build-wasm.sh needs.
      devShells = each (pkgs: {
        default = pkgs.mkShell {
          packages = [
            pkgs.rustc
            pkgs.cargo
            pkgs.pkg-config
            pkgs.aws-lc
            pkgs.sqlite
            pkgs.wasm-bindgen-cli
            pkgs.nodejs
            # qxp-app's: WebKitGTK, GTK and the tray, as runtime.nix lists them.
            pkgs.webkitgtk_4_1
            pkgs.gtk3
            pkgs.libayatana-appindicator
          ];
        };
      });
    };
}
