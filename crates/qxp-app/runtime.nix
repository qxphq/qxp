# What qxp-app links and loads at run time: shared by flake.nix (built from
# source) and the prebuilt flake scripts/build-app.sh publishes. PKGBUILD
# lists the same as Arch packages.
pkgs: {
  buildInputs = [
    pkgs.webkitgtk_4_1
    pkgs.gtk3
    pkgs.libayatana-appindicator
    # HTTPS in WebKitGTK.
    pkgs.glib-networking
    # Voice messages: recording and playing.
    pkgs.gst_all_1.gst-plugins-base
    pkgs.gst_all_1.gst-plugins-good
    # The CLI's TLS crypto (aws-lc-sys) and database (rusqlite): nixpkgs
    # links its own copies instead of the ones the crates bundle.
    pkgs.aws-lc
    pkgs.sqlite
  ];
  # The tray library is loaded at run time, not linked.
  preFixup = ''
    gappsWrapperArgs+=(--prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath [ pkgs.libayatana-appindicator ]})
  '';
}
