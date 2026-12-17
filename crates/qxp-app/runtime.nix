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
    # Voice messages: recording (MediaRecorder needs gst-plugins-bad's
    # uritranscodebin) and playing.
    pkgs.gst_all_1.gst-plugins-base
    pkgs.gst_all_1.gst-plugins-good
    pkgs.gst_all_1.gst-plugins-bad
    # Videos and GIFs (GIPHY's MP4s): the H.264 decoder.
    pkgs.gst_all_1.gst-libav
  ];
  # The tray library is loaded at run time, not linked.
  preFixup = ''
    gappsWrapperArgs+=(--prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath [ pkgs.libayatana-appindicator ]})
  '';
}
