# qxp-app

The desktop app for Linux: the web client from `https://qxp.chat` in a
native window (Tauri, on the system's WebKitGTK), hidden in the tray when
closed, with desktop notifications.

**In scope:** the window, the tray (Show, Quit), Ctrl+W (hide) and Ctrl+Q
(quit), one running copy, and
what the page needs from the webview: notifications that stay allowed
across starts, the microphone for voice messages, and other sites opened in
the browser. The page runs as in a browser, with no bridge to native code.

**Out of scope:** anything the web client does (see `web/`), packages, and
other platforms for now.

Notifications come from the page while it runs: the webview has no Web
Push, so none arrive once the app is quit. Its storage is its own, so the
first start is a new device: restore the profile there.

## Install

Prebuilt for x86_64, from the relay's site:

```sh
nix profile add https://qxp.chat/app/nix.tar.gz                     # any Linux with Nix
sudo pacman -U https://qxp.chat/app/qxp-app-x86_64.pkg.tar.zst      # Arch
```

The same command again updates (`nix profile upgrade --all` too). Both
install `qxp-app`, the `qxp` command line client (`crates/qxp-cli`, for
agents), a launcher entry (`qxp.desktop`) and its icon, so the app
shows in the desktop's app menu. GNOME shows tray
icons only with the AppIndicator extension; Waybar shows them.

`scripts/deploy-relay.sh` builds and uploads these with
`scripts/build-app.sh`, only when what goes into the app changed: the web
client is not part of it. From a checkout, `nix profile add .` builds from
source.

## Build

```sh
cargo run -p qxp-app
```

Not built by a plain `cargo build` (`default-members`): it needs the
WebKitGTK and tray development packages. On Ubuntu:

```sh
sudo apt install pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev
```

`runtime.nix` (for both Nix flakes) and `PKGBUILD` must list the same libraries.
