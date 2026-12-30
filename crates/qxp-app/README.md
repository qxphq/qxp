# qxp-app

The desktop app for Linux: the web client in a native window (Tauri, on the
system's WebKitGTK), hidden in the tray when closed, with desktop
notifications.

**In scope:** the window, the tray (Show, Change relay, Quit), Ctrl+W (hide)
and Ctrl+Q (quit), one running copy, and
what the page needs from the webview: notifications that stay allowed
across starts, the microphone for voice messages, and other sites opened in
the browser, downloads saved where the user picks in a save dialog (a backup,
an exported chat, a saved file), the saved path in a toast, a key from the
system keyring, and `window.qxpApp`, so the page
names this device "qxp app" in the device list (`CLIENT-CONVENTIONS.md`) and offers
backups in Settings. The
page runs as in a browser, with no bridge to native code beyond those.

**Out of scope:** anything the web client does (see `web/`), packages, and
other platforms for now.

The relay is the user's: first start asks for its address (`https://qxp.chat`
pre-filled, one relay of many) and keeps it in
`~/.config/chat.qxp.app/origin`; "Change relay" in the tray asks again. The
app loads the web client from that site, which serves it beside the relay.
Another relay is another site with its own storage, so the profile is
restored there.

Notifications come from the page while it runs: the webview has no Web
Push, so none arrive once the app is quit. Its storage is its own, so the
first start is a new device: restore the profile there.

The key: 32 random bytes in the system keyring (Secret Service: GNOME
Keyring, KWallet), made on first start, given to the page as
`window.qxpStateKey`. The web client then saves its core state (seed, keys,
tokens, peers) encrypted with it (`stateCrypt` in `web/src/main.js`), so a
copy of `~/.local/share/chat.qxp.app/` does not reveal them; messages and
files stay plain, as in a browser. Without a keyring service the app logs
that and the state is saved plain; a state saved encrypted whose key is
gone does not open, and the recovery phrase restores the profile.

## Install and run

Prebuilt downloads are distributed from a separate site; this repository
does not host them. From a checkout:

```sh
nix profile add .            # installs qxp-app
nix build . && ./result/bin/qxp-app
cargo run -p qxp-app
```

`crates/qxp-app/PKGBUILD` builds the Arch package.

Not built by a plain `cargo build` (`default-members`): it needs the
WebKitGTK and tray development packages. On Ubuntu:

```sh
sudo apt install pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev
```

`runtime.nix` (for both Nix flakes) and `PKGBUILD` must list the same libraries.

**Tests:** `cargo test -p qxp-app` — what the setup page takes as a relay
address, what it refuses, that the page itself loads, and that a saved
path is escaped for the page's toast.
