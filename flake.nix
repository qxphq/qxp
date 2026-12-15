{
  description = "qxp: the desktop app for Linux";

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
          cargoBuildFlags = [ "-p" "qxp-app" ];

          # The tests are the workspace's, run by `cargo test`; none are the app's.
          doCheck = false;

          nativeBuildInputs = [ pkgs.pkg-config pkgs.wrapGAppsHook3 ];
          buildInputs = [
            pkgs.webkitgtk_4_1
            pkgs.gtk3
            pkgs.libayatana-appindicator
            # HTTPS in WebKitGTK.
            pkgs.glib-networking
            # Voice messages: recording and playing.
            pkgs.gst_all_1.gst-plugins-base
            pkgs.gst_all_1.gst-plugins-good
          ];

          # The tray library is loaded at run time, not linked.
          preFixup = ''
            gappsWrapperArgs+=(--prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath [ pkgs.libayatana-appindicator ]})
          '';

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
