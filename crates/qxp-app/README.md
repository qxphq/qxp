# qxp-app

The desktop app for Linux: the web client from `https://qxp.chat` in a
native window (Tauri, on the system's WebKitGTK), hidden in the tray when
closed, with desktop notifications.

**In scope:** the window, the tray (Show, Quit), Ctrl+W (hide) and Ctrl+Q
(quit), one running copy, and
what the page needs from the webview: notifications that stay allowed
across starts, the microphone for voice messages, and other sites opened in
the browser, downloads saved to the Downloads folder (backups and exported
chats), a key from the system keyring, and `window.qxpApp`, so the page
names this device "qxp app" in the device list (`CLIENT-CONVENTIONS.md`) and offers
backups in Settings. The
page runs as in a browser, with no bridge to native code beyond those.

**Out of scope:** anything the web client does (see `web/`), packages, and
other platforms for now.

Notifications come from the page while it runs: the webview has no Web
Push, so none arrive once the app is quit. Its storage is its own, so the
first start is a new device: restore the profile there.

The key: 32 random bytes in the system keyring (Secret Service: GNOME
Keyring, KWallet), made on first start, given to qxp.chat pages as
`window.qxpStateKey`. The web client then saves its core state (seed, keys,
tokens, peers) encrypted with it (`stateCrypt` in `web/src/main.js`), so a
copy of `~/.local/share/chat.qxp.app/` does not reveal them; messages and
files stay plain, as in a browser. Without a keyring service the app logs
that and the state is saved plain; a state saved encrypted whose key is
gone does not open, and the recovery phrase restores the profile.

## Install

Prebuilt for x86_64, from the relay's site:

```sh
nix profile add https://qxp.chat/app/nix.tar.gz       # any Linux with Nix
```

Arch (download first: pacman wants a signature for a URL, and the
package is unsigned):

```sh
curl -LO https://qxp.chat/app/qxp-app-x86_64.pkg.tar.zst
sudo pacman -U ./qxp-app-x86_64.pkg.tar.zst
```

The same commands again update (`nix profile upgrade --all` too). Both
install `qxp-app`, a launcher entry (`qxp.desktop`) and its icon, so the app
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
