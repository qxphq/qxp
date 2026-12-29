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
  <a href="#run">Run</a> &middot;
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

- 🌐 **Web** — the PWA at [qxp.chat](https://qxp.chat), installable, no app store.
- 💻 **Desktop** — `qxp-app`, the same web client in a Linux tray window.
- 🖥️ **Terminal** — `qxp`, a ratatui TUI.
- 🤖 **Command line** — `qxp-cli`, one-shot commands for people and agents.

All clients share the state machine in `qxp-client-core` and the wire rules
in `SPEC.md`.

## Run

Open [qxp.chat](https://qxp.chat), create a profile, and pick a relay — or
build from source:

```sh
cargo build --release -p qxp        # TUI
cargo build --release -p qxp-cli    # CLI
cargo build --release -p qxp-relay  # relay
nix build .#qxp                     # Nix package
```

A profile is a keypair derived from a 12-word recovery phrase, not an
account.

## Design

- 🔐 **End-to-end encrypted** — only the sender signs, only the recipient decrypts.
- 🪪 **Anonymous** — no emails, no phone numbers, no directory.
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
