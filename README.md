<div align="center">
  <img src="web/icon.svg" width="96" alt="The qxp logomark.">
</div>

<p align="center">
  <strong>Private chat for small circles: end-to-end encrypted, no account, replaceable relays</strong>
</p>

<p align="center">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-stable-b7410e.svg?logo=rust&amp;logoColor=white" alt="Rust: stable"></a>
  <a href="SPEC.md"><img src="https://img.shields.io/badge/protocol-v0-lightgrey.svg" alt="Protocol: v0"></a>
  <a href="#clients"><img src="https://img.shields.io/badge/platform-Linux-333333.svg?logo=linux&amp;logoColor=white" alt="Platform: Linux"></a>
</p>

<p align="center">
  <a href="#clients">Clients</a> &middot;
  <a href="#install">Install</a> &middot;
  <a href="#relay">Relay</a> &middot;
  <a href="#design">Design</a> &middot;
  <a href="SPEC.md">Protocol</a> &middot;
  <a href="https://about.qxp.chat">Project page</a> &middot;
  <a href="#license">License</a>
</p>

---

qxp is a small messaging protocol for groups of people who trust each
other. Clients own identity and chat state; relays store encrypted packets
without knowing who sent them or who they are for.

## Clients

- 🌐 **Web** — the PWA, installable, no app store; any deployment serves it
  beside its relay ([qxp.chat](https://qxp.chat) is one).
- 💻 **Desktop** — `qxp-app`, the same web client in a Linux tray window.
- 🖥️ **Terminal** — `qxp`, a ratatui TUI.
- 🤖 **Command line** — `qxp-cli`, one-shot commands for people and agents.

All clients share the state machine in `qxp-client-core` and the wire rules
in `SPEC.md`.

## Install

The web app is a PWA, served by any deployment beside its relay — for
example [qxp.chat](https://qxp.chat). Open it: on iPhone or iPad use Share →
Add to Home Screen; in a Chromium-based browser on Android or desktop use the
install button in the address bar.

The clients and the relay come from this repository, with [Nix](https://nixos.org) or [stable Rust](https://rustup.rs):

```sh
nix profile add github:qxphq/qxp#qxp        # terminal client
nix profile add github:qxphq/qxp#qxp-cli    # command line client
nix profile add github:qxphq/qxp#qxp-relay  # relay
nix profile add github:qxphq/qxp            # desktop app

cargo install --locked --git https://github.com/qxphq/qxp qxp
cargo install --locked --git https://github.com/qxphq/qxp qxp-cli
cargo install --locked --git https://github.com/qxphq/qxp qxp-relay
cargo install --locked --git https://github.com/qxphq/qxp qxp-app    # WebKitGTK dev packages
```

## Relay

Run your own with one program; the protocol says nothing about who operates
it. On an Ubuntu server behind Caddy at `https://<host>`:

```sh
scripts/deploy-relay.sh <host> <user>   # build, upload, harden, serve web + relay
```

A second relay on the same server — same binary, user and web app, its own
database, port, limits and Caddy site block:

```sh
scripts/deploy-relay.sh <host> <user> <relay-id>
```

Adding `open-invites` makes its front page hand out invites, as a QR code or
right in the browser:

```sh
scripts/deploy-relay.sh <host> <user> demo open-invites
```

Or run the binary by hand, TLS in front:

```sh
cargo build --release -p qxp-relay
qxp-relay serve --db relay.db --listen 127.0.0.1:8080
qxp-relay provision --db relay.db --origin https://relay.example   # first invite
```

## Design

- 🔐 **End-to-end encrypted** — only the sender signs, only the recipient decrypts.
- 🪪 **Anonymous** — no emails, no phone numbers, no user lookup.
- 🔁 **Replaceable relays** — one small program; the protocol says nothing
  about who operates it.
- 🪶 **Dead simple** — permanent integrity over transient polish; byte-exact
  `SPEC.md` plus `test-vectors.json`.
- 🗂️ **Multi-device** — devices sync chats and history through the relay.

## Documentation

[`SPEC.md`](SPEC.md) is normative: wire format and rules, pinned by
[`test-vectors.json`](test-vectors.json). [`ARCHITECTURE.md`](ARCHITECTURE.md)
and [`CLIENT-CONVENTIONS.md`](CLIENT-CONVENTIONS.md) cover the shared
implementation. Crate, `web/`, `site/` and `assets/` READMEs describe each
part.

## License

[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
