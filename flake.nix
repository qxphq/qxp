{
  description = "qxp: the desktop app for Linux, and the qxp command line client";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      each = f: nixpkgs.lib.genAttrs
        [ "x86_64-linux" "aarch64-linux" ]
        (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "qxp-app";
          version = "0.0.0";
          src = ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "qxp-app" "-p" "qxp-cli" ];

          # The CLI's TLS library (aws-lc-sys) built from its own source and
          # linked in, not looked up on the system.
          env.AWS_LC_SYS_USE_SYSTEM = "0";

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
    };
}
